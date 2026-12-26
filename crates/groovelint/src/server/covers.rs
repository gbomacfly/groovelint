//! Copying, uploading and embedding covers.

use super::*;
use axum::extract::multipart::MultipartError;
use axum::extract::Multipart;
use groovelint_core::album::Kind;
use groovelint_core::cover::{self, Plans};
use groovelint_core::db::File;
use groovelint_core::journal::hash;
use groovelint_core::t;
use std::collections::HashMap;

/// The picture and the names of many tracks.
pub const MAX_UPLOAD: usize = cover::MAX_BYTES + (4 << 20);
/// Folders of one preview for the whole library.
const MAX_FOLDERS: usize = 1000;
/// Hits of the search for another album.
const MAX_HITS: usize = 40;

/// A picture to choose from.
pub struct Source {
    pub library: i64,
    /// The file that has it.
    pub path: String,
    pub embedded: bool,
    /// Shorter side in pixels.
    pub pixels: i64,
    pub bytes: usize,
    /// How many files have the same.
    pub count: usize,
}

pub struct TrackChoice {
    pub path: String,
    pub name: String,
    pub pixels: Option<i64>,
    pub supported: bool,
}

pub struct EditPage {
    pub library: i64,
    pub folder: String,
    pub loose: bool,
    pub tracks: Vec<TrackChoice>,
    pub sources: Vec<Source>,
    /// From the other folder.
    pub others: Vec<Source>,
    pub q: String,
    /// Library, folder and name.
    pub hits: Vec<(i64, String, String)>,
    /// The only track it is wanted for.
    pub only: Option<String>,
    pub online: online_covers::Part,
}

#[derive(Deserialize)]
pub struct EditQuery {
    lib: i64,
    folder: String,
    #[serde(default)]
    q: String,
    from_lib: Option<i64>,
    #[serde(default)]
    from: String,
    #[serde(flatten)]
    pub(super) online: online_covers::Question,
}

/// What the scan knows about a folder and everything below.
pub(super) struct Folder {
    pub library: Library,
    pub files: Vec<File>,
    pub covers: Vec<groovelint_core::db::Cover>,
}

pub(super) fn load(app: &App, library: i64, folder: &str) -> Result<Option<Folder>> {
    let Some(library) = app.libraries.iter().find(|l| l.id == library) else {
        return Ok(None);
    };
    let path = Path::new(folder);
    let db = lock(&app.db);
    let mut covers = db.covers(library.id)?;
    covers.retain(|c| c.path.starts_with(path));
    Ok(Some(Folder {
        library: library.clone(),
        files: db.files_below(library.id, path)?,
        covers,
    }))
}

/// The files of the albums in exactly this folder, disc folders included.
pub(super) fn own<'a>(files: &'a [File], folder: &Path) -> (Vec<&'a File>, bool) {
    let albums = group(files);
    let here = || albums.iter().filter(|a| a.folder == folder);
    let loose = here().any(|a| a.kind == Kind::Loose) || here().count() > 1;
    (here().flat_map(|a| a.files.clone()).collect(), loose)
}

/// All different pictures of a folder, cover files first.
fn sources(folder: &Folder, files: &[&File]) -> Vec<Source> {
    let folders: BTreeSet<&Path> = files.iter().filter_map(|f| f.path.parent()).collect();
    let covers = folder.covers.iter().map(|c| &c.path);
    let covers = covers.filter(|c| c.parent().is_some_and(|p| folders.contains(p)));
    let covers = covers.map(|c| (c, false));
    let with_picture = |f: &&&File| f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0);
    let embedded = files.iter().filter(with_picture).map(|f| (&f.path, true));
    let mut out: Vec<(String, Source)> = Vec::new();
    for (path, embedded) in covers.chain(embedded) {
        let full = folder.library.path.join(path);
        let Some(data) = picture_of(&full, embedded) else {
            continue;
        };
        let hash = hash(&data);
        if let Some((_, s)) = out.iter_mut().find(|(h, _)| *h == hash) {
            s.count += 1;
            continue;
        }
        let source = Source {
            library: folder.library.id,
            path: path.to_string_lossy().into_owned(),
            embedded,
            pixels: cover::shorter_side(&data),
            bytes: data.len(),
            count: 1,
        };
        out.push((hash, source));
    }
    out.into_iter().map(|(_, s)| s).collect()
}

pub(super) fn picture_of(path: &Path, embedded: bool) -> Option<Vec<u8>> {
    match embedded {
        true => embedded_cover(path),
        false => std::fs::read(path).ok(),
    }
    .filter(|d| image_type(d).is_some())
}

pub(super) async fn edit(State(app): State<Arc<App>>, Query(q): Query<EditQuery>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let Some(folder) = load(&app, q.lib, &q.folder)? else {
            return Ok(not_found(t!("This music folder is unknown.")));
        };
        let (files, loose) = own(&folder.files, Path::new(&q.folder));
        if files.is_empty() {
            return Ok(not_found(t!(
                "There is no music in this folder (any more)."
            )));
        }
        let mut others = Vec::new();
        if let Some(lib) = q.from_lib {
            if let Some(other) = load(&app, lib, &q.from)? {
                others = sources(&other, &own(&other.files, Path::new(&q.from)).0);
            }
        }
        let (only, online) = online_covers::part(&app, &view.config, &files, loose, &q.online);
        let track = |f: &&File| TrackChoice {
            path: f.path.to_string_lossy().into_owned(),
            name: f
                .path
                .strip_prefix(&q.folder)
                .unwrap_or(&f.path)
                .to_string_lossy()
                .into_owned(),
            pixels: f
                .track
                .as_ref()
                .ok()
                .filter(|t| t.embedded_pictures > 0)
                .map(|t| t.embedded_pixels),
            supported: f.track.is_ok() && edit::supported(&f.path),
        };
        let page = EditPage {
            library: q.lib,
            loose,
            tracks: files.iter().map(track).collect(),
            sources: sources(&folder, &files),
            others,
            hits: search(&app, &q.q)?,
            only,
            online,
            q: q.q,
            folder: q.folder,
        };
        Ok(html(ui::covers::edit(&app, &view, &page)))
    })
    .await
}

fn search(app: &App, text: &str) -> Result<Vec<(i64, String, String)>> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let mut out = Vec::new();
    if words.is_empty() {
        return Ok(out);
    }
    for lib in &app.libraries {
        let files = lock(&app.db).files(lib.id)?;
        for album in group(&files) {
            let folder = album.folder.to_string_lossy().into_owned();
            let name = [album.artist.as_deref(), album.title.as_deref()];
            let name = name.into_iter().flatten().collect::<Vec<_>>().join(" – ");
            let all = format!("{folder} {name}").to_lowercase();
            if words.iter().all(|w| all.contains(w)) && out.len() < MAX_HITS {
                out.push((lib.id, folder, name));
            }
        }
    }
    out.dedup_by(|a, b| (a.0, &a.1) == (b.0, &b.1));
    Ok(out)
}

#[derive(Default)]
struct Form {
    values: Vec<(String, String)>,
    upload: Option<Vec<u8>>,
}

impl Form {
    async fn read(mut body: Multipart) -> Result<Self, MultipartError> {
        let mut form = Self::default();
        while let Some(part) = body.next_field().await? {
            let name = part.name().unwrap_or_default().to_owned();
            if name == "upload" {
                let data = part.bytes().await?;
                form.upload = (!data.is_empty()).then(|| data.to_vec());
            } else {
                form.values.push((name, part.text().await?));
            }
        }
        Ok(form)
    }
}

fn bad_request(text: &str) -> Response {
    let page = html(ui::message(t!("This does not work"), text));
    (StatusCode::BAD_REQUEST, page).into_response()
}

pub(super) async fn plan(State(app): State<Arc<App>>, body: Multipart) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = match Form::read(body).await {
        Ok(f) => f,
        Err(e) => return Ok(bad_request(&e.body_text())),
    };
    blocking(move || {
        let get = |name| field(&form.values, name).unwrap_or_default();
        let name = get("folder");
        let library = get("lib").parse().unwrap_or(-1);
        let Some(folder) = load(&app, library, name)? else {
            return Ok(bad_request(t!("This music folder is unknown.")));
        };
        let (files, loose) = own(&folder.files, Path::new(name));
        let image = match get("source").strip_prefix("online:") {
            Some(id) => {
                let question = online_covers::Question::from_form(&form.values);
                online_covers::chosen(&app, &files, loose, &question, id)
            }
            None => Ok(chosen(&app, get("source"), form.upload.as_deref())?),
        };
        let image = match image {
            Ok(Some(i)) => i,
            Err(e) => return Ok(bad_request(&e)),
            Ok(None) => return Ok(bad_request(t!("Choose a picture first."))),
        };
        let max = get("size")
            .parse()
            .ok()
            .filter(|n| (100..=5000).contains(n));
        let tags = match cover::check(&image).and_then(|()| cover::for_tags(&image, max)) {
            Ok(t) => t,
            Err(e) => return Ok(bad_request(&e)),
        };
        let wanted: BTreeSet<&str> = form
            .values
            .iter()
            .filter(|(n, _)| n == "track")
            .map(|(_, v)| v.as_str())
            .collect();
        let mut plans = Plans::default();
        let root = &folder.library.path;
        for f in files {
            // compared, not opened as given: only files the scan knows count
            if wanted.contains(f.path.to_string_lossy().as_ref()) {
                plans.embed(root, &f.path, false, &tags);
            }
        }
        if field(&form.values, "file").is_some() {
            let here = folder.covers.iter().map(|c| c.path.as_path());
            let here: Vec<&Path> = here
                .filter(|c| c.parent() == Some(Path::new(name)))
                .collect();
            plans.save(root, Path::new(name), &here, &image);
        }
        let title = match name {
            "" => t!("Cover").to_owned(),
            name => t!("Cover for {}", name),
        };
        finish(&app, &title, plans)
    })
    .await
}

/// The picture from the form: uploaded or in a file the scan knows.
fn chosen(app: &App, source: &str, upload: Option<&[u8]>) -> Result<Option<Vec<u8>>> {
    if source == "upload" || source.is_empty() {
        return Ok(upload.map(<[u8]>::to_vec));
    }
    let Some((library, path)) = source.split_once(':') else {
        return Ok(None);
    };
    known_picture(app, library.parse().unwrap_or(-1), path)
}

fn known_picture(app: &App, library: i64, path: &str) -> Result<Option<Vec<u8>>> {
    let parent = Path::new(path).parent().unwrap_or(Path::new(""));
    let Some(folder) = load(app, library, &parent.to_string_lossy())? else {
        return Ok(None);
    };
    let is = |p: &Path| p.to_string_lossy() == path;
    let cover = folder.covers.iter().map(|c| (&c.path, false));
    let mut all = cover.chain(folder.files.iter().map(|f| (&f.path, true)));
    let found = all.find(|(p, _)| is(p));
    Ok(found.and_then(|(p, embedded)| picture_of(&folder.library.path.join(p), embedded)))
}

/// Stores the preview, or says why there is none.
fn finish(app: &App, title: &str, plans: Plans) -> Result<Response> {
    let refused = plans.refused.len();
    if plans.plans.is_empty() {
        return Ok(match plans.refused.first() {
            Some((path, why)) => bad_request(&t!(
                "{} files cannot be changed, for example {}: {}.",
                refused,
                path.to_string_lossy(),
                why
            )),
            None => to_run(None),
        });
    }
    let title = match refused {
        0 => title.to_owned(),
        n => t!("{} ({} files cannot be changed)", title, n),
    };
    let mut db = lock(&app.db);
    let run = db.new_run(&title, now(), &[])?;
    let pictures: Vec<&[u8]> = plans.pictures.iter().map(Vec::as_slice).collect();
    db.extend_run(run, &plans.plans, &pictures)?;
    Ok(to_run(Some(run)))
}

/// What can be done for the whole library.
#[derive(Default)]
pub struct Todo {
    /// Tracks without a picture whose folder has a cover file.
    pub embed: usize,
    /// Albums with embedded pictures, but without a cover file.
    pub save: usize,
    /// Library, folder and name of albums without any cover.
    pub without: Vec<(i64, String, String)>,
    /// Albums whose cover is too small.
    pub small: usize,
    pub job: crate::online::CoversJob,
}

fn has_picture(f: &File) -> bool {
    f.track.as_ref().is_ok_and(|t| t.embedded_pictures > 0)
}

/// Tracks to embed the cover file into, with that file.
fn to_embed<'a>(
    files: &'a [File],
    covers: &'a [groovelint_core::db::Cover],
) -> Vec<(&'a Path, Vec<&'a File>)> {
    let mut best: HashMap<&Path, &groovelint_core::db::Cover> = HashMap::new();
    for c in covers {
        let slot = best
            .entry(c.path.parent().unwrap_or(Path::new("")))
            .or_insert(c);
        if c.pixels > slot.pixels {
            *slot = c;
        }
    }
    let mut out: BTreeMap<&Path, Vec<&File>> = BTreeMap::new();
    for album in group(files).iter().filter(|a| a.kind != Kind::Loose) {
        for f in &album.files {
            let missing = f.track.as_ref().is_ok_and(|t| t.embedded_pictures == 0);
            let own = f.path.parent().and_then(|p| best.get(p));
            let cover = own.or_else(|| best.get(album.folder.as_path()));
            if let (true, true, Some(c)) = (missing, edit::supported(&f.path), cover) {
                out.entry(&c.path).or_default().push(f);
            }
        }
    }
    out.into_iter().collect()
}

/// Albums whose embedded cover can be saved as a file, with the best track.
fn to_save<'a>(
    files: &'a [File],
    covers: &[groovelint_core::db::Cover],
) -> Vec<(PathBuf, &'a File)> {
    let with: BTreeSet<&Path> = covers.iter().filter_map(|c| c.path.parent()).collect();
    let albums = group(files);
    let mut folders: HashMap<&Path, usize> = HashMap::new();
    for a in &albums {
        *folders.entry(&a.folder).or_default() += 1;
    }
    let albums = albums.iter().filter(|a| {
        // several albums in one folder cannot share a cover file
        a.kind != Kind::Loose
            && folders[a.folder.as_path()] == 1
            && a.folder != Path::new("")
            && !with.contains(a.folder.as_path())
            && !a
                .files
                .iter()
                .any(|f| f.path.parent().is_some_and(|p| with.contains(p)))
    });
    let best = |a: &groovelint_core::album::Album<'a>| {
        let pictures = a.files.iter().copied().filter(|f| has_picture(f));
        pictures.max_by_key(|f| f.track.as_ref().map_or(0, |t| t.embedded_pixels))
    };
    albums
        .filter_map(|a| Some((a.folder.clone(), best(a)?)))
        .collect()
}

pub(super) fn has_finding(a: &crate::report::AlbumReport, rule: &str) -> bool {
    a.findings.iter().any(|f| f.rule == rule)
}

pub(super) async fn overview(State(app): State<Arc<App>>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        let mut todo = Todo::default();
        for lib in &app.libraries {
            let (files, covers) = {
                let db = lock(&app.db);
                (db.files(lib.id)?, db.covers(lib.id)?)
            };
            let embed = to_embed(&files, &covers);
            todo.embed += embed.iter().map(|(_, f)| f.len()).sum::<usize>();
            todo.save += to_save(&files, &covers).len();
        }
        for a in &view.report.albums {
            if has_finding(a, "cover-missing") {
                let name = [a.artist.as_deref(), a.title.as_deref()];
                let name = name.into_iter().flatten().collect::<Vec<_>>().join(" – ");
                todo.without.push((a.library_id, a.folder.clone(), name));
            }
        }
        let small = |a: &&crate::report::AlbumReport| has_finding(a, "cover-small");
        todo.small = view.report.albums.iter().filter(small).count();
        todo.job = lock(&app.online.covers_job).clone();
        Ok(html(ui::covers::overview(&app, &view, &todo)))
    })
    .await
}

pub(super) async fn plan_all(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    if let Some(r) = still_changing(&app) {
        return Ok(r);
    }
    let form = fields(&body);
    blocking(move || {
        let folder = folder_field(&form);
        let max = field(&form, "size").and_then(|n| n.parse().ok());
        let max = max.filter(|n| (100..=5000).contains(n));
        let embed = field(&form, "action") == Some("embed");
        let mut title = match embed {
            true => t!("Embed cover files"),
            false => t!("Save embedded covers as files"),
        }
        .to_owned();
        if !folder.is_empty() {
            title += &format!(" {}", t!("in {}", folder));
        }
        let mut run = None;
        let mut refused = Plans::default();
        let mut left = MAX_FOLDERS;
        // folder by folder, so that not all pictures are in memory at once
        let mut store = |plans: Plans| -> Result<()> {
            refused.refused.extend(plans.refused);
            if plans.plans.is_empty() {
                return Ok(());
            }
            let mut db = lock(&app.db);
            let id = match run {
                Some(id) => id,
                None => *run.insert(db.new_run(&title, now(), &[])?),
            };
            let pictures: Vec<&[u8]> = plans.pictures.iter().map(Vec::as_slice).collect();
            Ok(db.extend_run(id, &plans.plans, &pictures)?)
        };
        for lib in &app.libraries {
            let Some(all) = load(&app, lib.id, "")? else {
                continue;
            };
            let below = |p: &Path| p.starts_with(&folder);
            if embed {
                let mut jobs = to_embed(&all.files, &all.covers);
                jobs.retain(|(c, _)| below(c));
                for (cover, files) in jobs.into_iter().take(left) {
                    left -= 1;
                    let mut plans = Plans::default();
                    let read = std::fs::read(lib.path.join(cover)).map_err(|e| e.to_string());
                    match read.and_then(|d| cover::for_tags(&d, max)) {
                        Ok(image) => {
                            for f in files {
                                plans.embed(&lib.path, &f.path, true, &image);
                            }
                        }
                        Err(e) => plans.refused.push((cover.to_path_buf(), e)),
                    }
                    store(plans)?;
                }
            } else {
                let mut jobs = to_save(&all.files, &all.covers);
                jobs.retain(|(f, _)| below(f));
                for (folder, file) in jobs.into_iter().take(left) {
                    left -= 1;
                    let mut plans = Plans::default();
                    let Some(d) = embedded_cover(&lib.path.join(&file.path)) else {
                        continue;
                    };
                    match cover::check(&d) {
                        Ok(()) => plans.save(&lib.path, &folder, &[], &d),
                        Err(e) => plans.refused.push((file.path.clone(), e)),
                    }
                    store(plans)?;
                }
            }
        }
        match run {
            None => finish(&app, &title, refused),
            Some(id) => Ok(to_run(Some(id))),
        }
    })
    .await
}

#[derive(Deserialize)]
pub struct ImageQuery {
    lib: i64,
    path: String,
}

/// The picture of a file the scan knows.
pub(super) async fn image(State(app): State<Arc<App>>, Query(q): Query<ImageQuery>) -> Reply {
    let data = blocking(move || known_picture(&app, q.lib, &q.path)).await?;
    Ok(send_image(data, "no-cache"))
}

/// A picture of the journal.
pub(super) async fn picture(
    State(app): State<Arc<App>>,
    UrlPath((run, hash)): UrlPath<(i64, String)>,
) -> Reply {
    let data = blocking(move || Ok(lock(&app.db).picture(run, &hash)?)).await?;
    let data = data.map(|d| match edit::image(&d) {
        Some(image) => image.to_vec(),
        None => d,
    });
    // the address contains the hash, so it always means the same picture
    Ok(send_image(data, "max-age=31536000, immutable"))
}

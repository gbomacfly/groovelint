//! Takes back everything since a point in time.

use super::*;
use groovelint_core::journal::{Run, Status};
use std::collections::HashSet;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Since {
    /// Seconds since 1970, from the browser, which knows its time zone.
    at: String,
    /// The same as typed, for browsers without scripts: in the time zone of the server.
    from: String,
    minutes: String,
    /// This change and all that came after it.
    run: String,
}

/// The changes, the last one first; an error is for the person.
fn chosen(app: &App, q: &Since) -> Result<std::result::Result<Vec<Run>, String>> {
    let db = lock(&app.db);
    if let Ok(id) = q.run.parse::<i64>() {
        let Some(first) = db.run(id)?.filter(|r| r.started) else {
            return Ok(Err(t!("This change does not exist (any more).").to_owned()));
        };
        let mut all = db.runs_since(first.applied)?;
        // several can have the same second
        all.retain(|r| (r.applied, r.id) >= (first.applied, first.id));
        return Ok(Ok(all));
    }
    let time = match (q.minutes.parse::<i64>(), q.at.parse::<i64>()) {
        (Ok(m), _) => Some(now().saturating_sub(m.clamp(0, 100_000_000) * 60)),
        (_, Ok(at)) => Some(at),
        _ => q.from.parse::<jiff::civil::DateTime>().ok().and_then(|t| {
            let zoned = t.to_zoned_datetime(jiff::tz::TimeZone::system()).ok()?;
            Some(zoned.timestamp().as_second())
        }),
    };
    match time {
        Some(t) => Ok(Ok(db.runs_since(t)?)),
        None => Ok(Err(t!("Enter a day and a time.").to_owned())),
    }
}

/// Whether there is something to take back, and it is still possible.
pub(crate) fn possible(run: &Run) -> bool {
    run.cleaned == 0 && run.count(Status::Done) > 0
}

pub(super) async fn page(State(app): State<Arc<App>>, Query(q): Query<Since>) -> Reply {
    blocking(move || {
        let view = app.fresh_view()?;
        Ok(match chosen(&app, &q)? {
            Ok(runs) => html(ui::since::page(&app, &view, &runs)),
            Err(why) => {
                let page = html(ui::message(t!("Take back changes"), &why));
                (StatusCode::BAD_REQUEST, page).into_response()
            }
        })
    })
    .await
}

/// Exactly what the page has shown, not what has come in the meantime.
pub(super) async fn undo(State(app): State<Arc<App>>, body: Bytes) -> Reply {
    let form = fields(&body);
    let ids: HashSet<i64> = form
        .iter()
        .filter(|(n, _)| n == "run")
        .filter_map(|(_, v)| v.parse().ok())
        .collect();
    blocking(move || {
        let mut runs = Vec::new();
        for id in ids {
            runs.extend(lock(&app.db).run(id)?.filter(possible));
        }
        runs.sort_by_key(|r| std::cmp::Reverse((r.applied, r.id)));
        // a double click is one request
        for r in runs.iter().filter(|r| !app.pending(r.id)) {
            app.request(Task::Undo(r.id, None));
        }
        Ok(())
    })
    .await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    Ok(Redirect::to("/changes").into_response())
}

-- The database of groovelint 0.4.8, with a file, a cover and an applied change.
-- /music stands for the music folder of the test. Made from the source at that time, never edit it.
CREATE TABLE IF NOT EXISTS library (
    id INTEGER PRIMARY KEY,
    path BLOB NOT NULL UNIQUE
);
CREATE TABLE file (
    library_id INTEGER NOT NULL REFERENCES library(id) ON DELETE CASCADE,
    path BLOB NOT NULL,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    ctime_ns INTEGER NOT NULL,
    error TEXT,
    title TEXT, artist TEXT, album TEXT, album_artist TEXT, genre TEXT, date TEXT,
    track_number TEXT, track_total TEXT, disc_number TEXT, mb_release_id TEXT,
    embedded_pictures INTEGER NOT NULL,
    embedded_pixels INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    several INTEGER NOT NULL DEFAULT 0,
    added INTEGER NOT NULL DEFAULT 0,
    uid INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (library_id, path)
) WITHOUT ROWID;
CREATE TABLE cover (
    library_id INTEGER NOT NULL REFERENCES library(id) ON DELETE CASCADE,
    path BLOB NOT NULL,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    ctime_ns INTEGER NOT NULL,
    pixels INTEGER NOT NULL,
    PRIMARY KEY (library_id, path)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS run (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created INTEGER NOT NULL,
    title TEXT NOT NULL,
    started INTEGER NOT NULL DEFAULT 0,
    remember TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS change (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
    library BLOB NOT NULL,
    path BLOB NOT NULL,
    before TEXT NOT NULL,
    after TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT
);
CREATE INDEX IF NOT EXISTS change_run ON change (run_id, status);
CREATE TABLE IF NOT EXISTS picture (
    run_id INTEGER NOT NULL REFERENCES run(id) ON DELETE CASCADE,
    hash TEXT NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (run_id, hash)
);

INSERT INTO library (id, path) VALUES (7, CAST('/music' AS BLOB));
INSERT INTO file (library_id, path, size, mtime_ns, ctime_ns, title, artist, album, genre, embedded_pictures, embedded_pixels, duration_ms, uid) VALUES (7, CAST('A/a.flac' AS BLOB), 100, 1700000000000000000, 1700000000000000000, 'One', 'Ann', 'Aura', 'Rock', 0, 0, 1000, 42);
INSERT INTO cover (library_id, path, size, mtime_ns, ctime_ns, pixels) VALUES (7, CAST('A/cover.jpg' AS BLOB), 5, 1, 1, 500);
INSERT INTO run (id, created, title, started, remember) VALUES (3, 1700000000, 'Genres merged into Rock', 1, 'Hard Rock'||char(10)||'Rock');
INSERT INTO change (id, run_id, library, path, before, after, status) VALUES (9, 3, CAST('/music' AS BLOB), CAST('A/a.flac' AS BLOB), '{"genre":["Hard Rock"]}', '{"genre":["Rock"]}', 'done');

PRAGMA user_version = 11;

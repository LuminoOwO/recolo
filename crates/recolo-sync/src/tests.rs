use super::*;
use recolo_core::{Kind, NewPin};
use recolo_server::web;
use std::sync::Arc;

struct Device {
    _dir: tempfile::TempDir,
    store: Store,
    state: State,
}

impl Device {
    fn new() -> Device {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("data")).unwrap();
        Device { state: State::default(), store, _dir: dir }
    }
    fn sync(&mut self, remote: &Remote) -> Report {
        let r = sync_all(&self.store, remote, &mut self.state).unwrap();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        r
    }
}

fn server() -> (tempfile::TempDir, String, String) {
    let d = tempfile::tempdir().unwrap();
    let store = Store::open(d.path()).unwrap();
    let server = web::Server::new(store, None);
    let token = server.tokens.add("test").unwrap();
    let addr = web::spawn(Arc::new(server));
    (d, format!("http://{addr}"), token)
}

fn note(text: &str, x: f64) -> NewPin {
    NewPin { kind: Some(Kind::Note), text: text.into(), x: Some(x), y: Some(0.0), ..Default::default() }
}

fn texts(store: &Store, id: &str) -> Vec<String> {
    let mut t: Vec<String> = store.load(id).unwrap().pins.iter().map(|p| p.text.clone()).collect();
    t.sort();
    t
}

#[test]
fn two_devices_end_up_with_the_same_boards_and_pictures() {
    let (_srv, url, token) = server();
    let remote = Remote::new(&url, &token).unwrap();
    let (mut pc, mut phone) = (Device::new(), Device::new());

    let board = pc.store.create("Trip").unwrap();
    let png = b"\x89PNG\r\n\x1a\nfake picture".to_vec();
    let asset = pc.store.import_asset(&board.id, "map.png", &png).unwrap();
    pc.store
        .update(&board.id, |b| {
            b.add_pin(note("packing list", 0.0))?;
            b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), x: Some(300.0), y: Some(0.0), ..Default::default() })?;
            Ok(())
        })
        .unwrap();

    let r = pc.sync(&remote);
    assert_eq!((r.sent, r.pictures_up), (1, 1), "{r:?}");
    let r = phone.sync(&remote);
    assert_eq!((r.received, r.pictures_down), (1, 1), "{r:?}");
    assert!(r.list_changed);
    assert_eq!(fs::read(phone.store.assets_dir(&board.id).join(&asset)).unwrap(), png, "the picture came along");

    // Both change it while apart; after a round each, both have everything.
    pc.store.update(&board.id, |b| b.add_pin(note("from the pc", 0.0)).map(|_| ())).unwrap();
    phone.store.update(&board.id, |b| b.add_pin(note("from the phone", 0.0)).map(|_| ())).unwrap();
    pc.sync(&remote);
    let r = phone.sync(&remote);
    assert_eq!(r.changed, vec![board.id.clone()], "the phone got the pc's pin");
    pc.sync(&remote);
    assert_eq!(texts(&pc.store, &board.id), texts(&phone.store, &board.id));
    assert_eq!(texts(&pc.store, &board.id), ["", "from the pc", "from the phone", "packing list"]);

    // Nothing changed: a round sends and receives nothing and writes nothing.
    let rev = pc.store.load(&board.id).unwrap().rev;
    let r = pc.sync(&remote);
    assert_eq!((r.sent, r.received, r.changed.len()), (0, 0, 0), "{r:?}");
    assert_eq!(pc.store.load(&board.id).unwrap().rev, rev);
    let r = phone.sync(&remote);
    assert_eq!((r.sent, r.received), (0, 0), "quiet on the other device too: {r:?}");
}

#[test]
fn a_picture_not_sent_yet_is_waiting_not_a_problem() {
    let (_srv, url, token) = server();
    let remote = Remote::new(&url, &token).unwrap();
    let (mut phone, mut pc) = (Device::new(), Device::new());
    let board = phone.store.create("Photos").unwrap();
    let jpg = b"\xff\xd8\xff\xe0 a big photo".repeat(1000);
    let asset = phone.store.import_asset(&board.id, "64133", &jpg).unwrap();
    phone.store.update(&board.id, |b| b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), x: Some(0.0), y: Some(0.0), ..Default::default() }).map(|_| ())).unwrap();
    // The phone's upload didn't happen (say, cut off): hide the file from it for one round.
    let file = phone.store.assets_dir(&board.id).join(&asset);
    fs::rename(&file, file.with_extension("away")).unwrap();
    let r = phone.sync(&remote);
    assert_eq!(r.pictures_up, 0);
    let r = pc.sync(&remote);
    assert_eq!(r.waiting, vec![asset.clone()], "the pc waits for it, no problem: {r:?}");
    // The phone has it again and sends it; the pc gets it on its next round.
    fs::rename(file.with_extension("away"), &file).unwrap();
    assert_eq!(phone.sync(&remote).pictures_up, 1);
    let r = pc.sync(&remote);
    assert_eq!((r.pictures_down, r.waiting.len()), (1, 0), "{r:?}");
    assert_eq!(fs::read(pc.store.assets_dir(&board.id).join(&asset)).unwrap(), jpg);
}

#[test]
fn deleting_a_board_reaches_the_other_devices() {
    let (_srv, url, token) = server();
    let remote = Remote::new(&url, &token).unwrap();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let board = pc.store.create("Old stuff").unwrap();
    pc.sync(&remote);
    phone.sync(&remote);
    assert!(phone.store.load(&board.id).is_ok());

    phone.store.delete(&board.id).unwrap();
    let r = phone.sync(&remote);
    assert_eq!(r.deleted_there, 1, "{r:?}");
    let r = pc.sync(&remote);
    assert_eq!(r.deleted_here, 1, "{r:?}");
    assert!(pc.store.load(&board.id).is_err(), "gone on the pc (moved to its trash)");
    assert!(pc.store.root().join("trash").read_dir().unwrap().next().is_some());
    // And it doesn't come back on later rounds.
    pc.sync(&remote);
    phone.sync(&remote);
    assert!(pc.store.load(&board.id).is_err() && phone.store.load(&board.id).is_err());
}

#[test]
fn a_board_changed_after_it_was_deleted_elsewhere_comes_back() {
    let (_srv, url, token) = server();
    let remote = Remote::new(&url, &token).unwrap();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let board = pc.store.create("Keep").unwrap();
    pc.sync(&remote);
    phone.sync(&remote);
    phone.store.delete(&board.id).unwrap();
    phone.sync(&remote);
    std::thread::sleep(Duration::from_millis(5));
    // The pc was offline and kept working on it after the phone deleted it.
    pc.store.update(&board.id, |b| b.add_pin(note("still needed", 0.0)).map(|_| ())).unwrap();
    pc.sync(&remote);
    assert!(pc.store.load(&board.id).is_ok(), "newer work isn't thrown away");
    phone.sync(&remote);
    assert_eq!(texts(&phone.store, &board.id), ["still needed"], "and it's back on the phone");
}

#[test]
fn wrong_token_and_addresses() {
    let (_srv, url, token) = server();
    assert_eq!(Remote::new(&url, &token).unwrap().check().unwrap(), "test");
    let bad = Remote::new(&url, "pb_wrong").unwrap();
    assert!(bad.check().unwrap_err().contains("token"));
    let mut dev = Device::new();
    assert!(sync_all(&dev.store, &bad, &mut dev.state).unwrap_err().contains("token"));
    assert!(Remote::new(&url, " ").is_err());
    assert_eq!(normalize_url("recolo.example.com/").unwrap(), "https://recolo.example.com");
    assert_eq!(normalize_url("http://192.168.1.5:8790").unwrap(), "http://192.168.1.5:8790");
    assert!(normalize_url("ftp://x").is_err() && normalize_url("").is_err());
    let off = Remote::new("http://127.0.0.1:9", &token).unwrap();
    assert!(off.check().is_err(), "nothing listening: a clear error, no hang");
}

#[test]
fn state_starts_over_for_another_server_or_folder() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("sync-state.json");
    let mut s = State::load(&f, "https://a", Path::new("/data"));
    s.boards.insert("x".into(), Known { local_rev: 3, server_updated: 9 });
    s.save(&f).unwrap();
    assert_eq!(State::load(&f, "https://a", Path::new("/data")).boards.len(), 1);
    assert!(State::load(&f, "https://b", Path::new("/data")).boards.is_empty());
    assert!(State::load(&f, "https://a", Path::new("/other")).boards.is_empty());
}

#[test]
fn big_files_travel_in_parts_and_go_on_where_they_stopped() {
    let (srv, url, token) = server();
    let remote = Remote::new(&url, &token).unwrap();
    let (mut pc, mut phone) = (Device::new(), Device::new());
    let board = pc.store.create("Videos").unwrap();
    pc.sync(&remote);
    phone.sync(&remote);
    // 300 000 bytes: five parts in tests.
    let bytes: Vec<u8> = (0..300_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let src = pc._dir.path().join("clip.mp4");
    fs::write(&src, &bytes).unwrap();
    recolo_core::ops::import_local(&pc.store, &board.id, &src, None, None, None, "app").unwrap();
    assert!(src.exists(), "the original stays where it was");
    let name = pc.store.load(&board.id).unwrap().pins[0].asset.clone().unwrap();
    let here = pc.store.asset_path(&board.id, &name).unwrap();
    // One part per call when there's no time: it goes on, it doesn't start over.
    let now = Instant::now();
    let mut calls = 1;
    while remote.put_asset(&board.id, &name, &here, now).unwrap() != Moved::Done {
        assert!(remote.assets(&board.id).unwrap().is_empty(), "not offered before it's complete");
        calls += 1;
    }
    assert_eq!(calls, 5);
    let there = Store::open(srv.path()).unwrap().asset_path(&board.id, &name).unwrap();
    assert_eq!(fs::read(&there).unwrap(), bytes);
    let dest = phone.store.assets_dir(&board.id).join(&name);
    let mut calls = 1;
    while remote.get_asset(&board.id, &name, &dest, now).unwrap() != Moved::Done {
        assert!(!dest.exists());
        calls += 1;
    }
    assert_eq!((calls, fs::read(&dest).unwrap()), (5, bytes.clone()));
    // Leftovers that don't belong to this file are noticed and thrown away.
    fs::remove_file(&dest).unwrap();
    fs::write(dest.with_file_name(format!(".part-{name}")), vec![7; 70_000]).unwrap();
    let later = Instant::now() + Duration::from_secs(20);
    assert!(remote.get_asset(&board.id, &name, &dest, later).unwrap_err().contains("damaged"));
    assert!(remote.get_asset(&board.id, &name, &dest, later).unwrap() == Moved::Done);
    // And in ordinary rounds.
    fs::remove_file(&dest).unwrap();
    pc.sync(&remote);
    let r = phone.sync(&remote);
    assert_eq!((r.pictures_down, r.more), (1, false));
    assert_eq!(fs::read(&dest).unwrap(), bytes);
    assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 1, "no leftovers");
}

#[test]
fn files_over_the_servers_limit_are_refused_before_sending() {
    let d = tempfile::tempdir().unwrap();
    let server = web::Server::new(Store::open(d.path()).unwrap(), None);
    server.set_max_file_mb(1).unwrap();
    let token = server.tokens.add("test").unwrap();
    let remote = Remote::new(&format!("http://{}", web::spawn(Arc::new(server))), &token).unwrap();
    let mut pc = Device::new();
    let board = pc.store.create("Videos").unwrap();
    recolo_core::ops::import_file(&pc.store, &board.id, "clip.mp4", &vec![1; 2_000_000], None, None, None, "app").unwrap();
    let r = sync_all(&pc.store, &remote, &mut pc.state).unwrap();
    assert!(r.problems[0].contains("too large"), "{:?}", r.problems);
}

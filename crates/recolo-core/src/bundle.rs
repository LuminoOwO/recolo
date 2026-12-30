//! Boards as single files (`.recolo`), for keeping a copy or handing a board to someone.
//!
//! It's an ordinary zip with the same layout as a board's folder, so any archive program opens it:
//!
//! ```text
//! board.json
//! assets/<picture or file>
//! boards/<id>/...               (its sub-boards, laid out the same way)
//! ```
//!
//! Only what the board shows goes in: not its trash, and not whether it's shared with AI (whoever
//! imports a board decides that anew).

use crate::{name_fingerprint, now_ms, slug, write_atomic, Board, Error, Result, Store, BOARD_URL};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// File name ending of an exported board.
pub const BUNDLE_EXT: &str = "recolo";
/// A board.json bigger than this isn't one.
const MAX_JSON: u64 = 256 << 20;

/// What an export left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exported {
    /// Pictures and files that aren't on this device (yet).
    pub missing: usize,
}

/// `Project ideas` → `Project ideas.recolo` (without characters that file systems refuse).
pub fn bundle_name(board: &str) -> String {
    let s: String = board.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.trim_matches('.').trim().chars().take(80).collect();
    format!("{}.{BUNDLE_EXT}", if s.is_empty() { "board" } else { &s })
}

impl Store {
    /// Writes a board with its pictures and files into one file.
    pub fn export(&self, id: &str, to: &Path) -> Result<Exported> {
        let boards = self.with_sub_boards(id)?;
        let mut done = Exported::default();
        let tmp = to.with_file_name(format!(".{}.{}.tmp", to.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), std::process::id()));
        let at = |e: std::io::Error| Error(format!("{}: {e}", to.display()));
        let result = (|| {
            let mut z = ZipWriter::new(File::create(&tmp).map_err(at)?);
            for b in &boards {
                let dir = if b.id == id { String::new() } else { format!("boards/{}/", b.id) };
                z.add(&format!("{dir}board.json"), &mut serde_json::to_vec_pretty(b)?.as_slice()).map_err(at)?;
                let files: BTreeSet<&str> = b.pins.iter().filter_map(|p| p.asset.as_deref()).collect();
                for f in files {
                    match self.asset_path(&b.id, f) {
                        Some(p) => z.add(&format!("{dir}assets/{f}"), &mut File::open(p)?).map_err(at)?,
                        None => done.missing += 1,
                    }
                }
            }
            z.finish().map_err(at)?;
            fs::rename(&tmp, to).map_err(at)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map(|_| done)
    }

    /// A board and all its sub-boards (and theirs), as they're exported.
    fn with_sub_boards(&self, id: &str) -> Result<Vec<Board>> {
        let mut out = vec![self.load(id)?];
        let mut i = 0;
        while i < out.len() {
            let refs: Vec<String> = out[i].pins.iter().filter_map(|p| p.board_ref().map(String::from)).collect();
            for r in refs {
                if out.iter().any(|b| b.id == r) {
                    continue;
                }
                // Boards it only links to stay where they are.
                if let Some(sub) = self.load(&r).ok().filter(|s| s.sub_of.as_deref() == Some(&out[i].id)) {
                    out.push(sub);
                }
            }
            i += 1;
        }
        for b in &mut out {
            b.trash.clear();
            b.deleted.clear();
            b.ai_share = false;
        }
        out[0].sub_of = None;
        Ok(out)
    }

    /// Makes a new board (with its sub-boards) from an exported file. `max_file`: the largest picture
    /// or file taken.
    pub fn import(&self, from: &Path, max_file: u64) -> Result<Board> {
        let file = File::open(from).map_err(|e| Error(format!("{}: {e}", from.display())))?;
        let mut z = ZipReader::open(file).map_err(|e| not_one(&e.to_string()))?;
        // Built beside the boards (names with a dot aren't listed), then moved into place.
        let tmp = self.board_dir(&format!(".import-{}-{}", std::process::id(), now_ms()));
        let result = self.import_into(&mut z, &tmp, max_file);
        let _ = fs::remove_dir_all(&tmp);
        result
    }

    fn import_into(&self, z: &mut ZipReader, tmp: &Path, max_file: u64) -> Result<Board> {
        let mut boards = vec![(self.unpack_board(z, "", &tmp.join("0"), max_file)?, tmp.join("0"))];
        for (i, old) in z.sub_boards().into_iter().enumerate() {
            let dir = tmp.join((i + 1).to_string());
            let mut b = self.unpack_board(z, &format!("boards/{old}/"), &dir, max_file)?;
            b.id = old;
            boards.push((b, dir));
        }
        let taken: BTreeSet<String> = self.list()?.into_iter().map(|b| b.name.to_lowercase()).collect();
        let main = &mut boards[0].0;
        let name = main.name.clone();
        let mut n = 2;
        while taken.contains(&main.name.to_lowercase()) {
            main.name = format!("{name} ({n})");
            n += 1;
        }
        // New ids, here and in the pins that show the sub-boards.
        let mut ids: BTreeMap<String, String> = BTreeMap::new();
        for (b, _) in &boards {
            let base = slug(&b.name);
            let mut id = base.clone();
            let mut n = 2;
            while self.board_dir(&id).exists() || ids.values().any(|v| *v == id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            ids.insert(b.id.clone(), id);
        }
        boards[0].0.sub_of = None;
        for (b, dir) in &mut boards {
            b.id = ids[&b.id].clone();
            b.sub_of = b.sub_of.take().and_then(|p| ids.get(&p).cloned());
            for p in &mut b.pins {
                if let Some(new) = p.board_ref().and_then(|r| ids.get(r)) {
                    p.url = Some(format!("{BOARD_URL}{new}"));
                }
            }
            write_atomic(&dir.join("board.json"), &serde_json::to_vec_pretty(b)?)?;
        }
        // The board itself last: once it's there, everything it shows is.
        for (b, dir) in boards.iter().rev() {
            fs::rename(dir, self.board_dir(&b.id))?;
        }
        Ok(boards.swap_remove(0).0)
    }

    /// One board out of the file, its pictures and files put into `dir`.
    fn unpack_board(&self, z: &mut ZipReader, prefix: &str, dir: &Path, max_file: u64) -> Result<Board> {
        let mut json = Vec::new();
        z.read(&format!("{prefix}board.json"), MAX_JSON, &mut json).map_err(|e| not_one(&e.to_string()))?;
        let mut b: Board = serde_json::from_slice(&json).map_err(|e| not_one(&format!("board.json: {e}")))?;
        fs::create_dir_all(dir.join("assets"))?;
        let mut names: BTreeMap<String, Option<String>> = BTreeMap::new();
        for p in &mut b.pins {
            let Some(a) = p.asset.clone() else { continue };
            let safe = !a.is_empty() && !a.starts_with('.') && !a.contains(['/', '\\']);
            if !names.contains_key(&a) {
                let got = if safe { self.unpack_asset(z, prefix, dir, &a, max_file)? } else { None };
                names.insert(a.clone(), got);
            }
            // Not in the file: the pin keeps the name, and shows that its picture is missing.
            match names.get(&a) {
                Some(Some(n)) => p.asset = Some(n.clone()),
                _ if !safe => p.asset = None,
                _ => {}
            }
        }
        b.name = b.name.trim().to_string();
        if b.name.is_empty() {
            b.name = "Imported board".into();
        }
        b.rev = 1;
        b.updated = now_ms();
        b.meta_updated = b.updated;
        b.ai_share = false;
        b.trash.clear();
        b.deleted.clear();
        b.repair();
        Ok(b)
    }

    /// One picture or file out of an exported board; the name it has now. `None`: it isn't in there.
    fn unpack_asset(&self, z: &mut ZipReader, prefix: &str, dir: &Path, name: &str, max: u64) -> Result<Option<String>> {
        let entry = format!("{prefix}assets/{name}");
        if !z.has(&entry) {
            return Ok(None);
        }
        let tmp = dir.join(".part");
        z.read(&entry, max, &mut BufWriter::new(File::create(&tmp)?)).map_err(|e| Error(format!("{name}: {e}")))?;
        // Names carry a fingerprint of the content, and syncing relies on that. Someone may have
        // changed a picture inside the file.
        let print = crate::fingerprint_file(&tmp)?;
        let name = if name_fingerprint(name) == Some(print.as_str()) { name.to_string() } else { crate::store::asset_name(name, &crate::file_head(&tmp)?, &print) };
        fs::rename(&tmp, dir.join("assets").join(&name))?;
        Ok(Some(name))
    }
}

fn not_one(why: &str) -> Error {
    Error(format!("this isn't an exported board ({why})"))
}

// ---------- zip ----------
// Just enough of the format: written uncompressed (pictures and videos are compressed already), read
// uncompressed or deflated (packed again by an archive program). Zip64 for more than 4 GB.

const BIG: u64 = 0xffff_ffff;

fn bad(why: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, why.to_string())
}

struct Entry {
    name: String,
    crc: u32,
    size: u64,
    packed: u64,
    offset: u64,
    method: u16,
}

struct ZipWriter {
    out: BufWriter<File>,
    entries: Vec<Entry>,
}

impl ZipWriter {
    fn new(f: File) -> ZipWriter {
        ZipWriter { out: BufWriter::with_capacity(1 << 20, f), entries: Vec::new() }
    }

    fn add(&mut self, name: &str, from: &mut dyn Read) -> std::io::Result<()> {
        let offset = self.out.stream_position()?;
        // Sizes and checksum are filled in afterwards; they always go into a zip64 field, so any size fits.
        let head = |crc: u32, size: u64| {
            let mut h = Vec::new();
            h.extend(0x0403_4b50u32.to_le_bytes());
            for v in [45u16, 0x0800, 0, 0, 0x21] {
                h.extend(v.to_le_bytes());
            }
            h.extend(crc.to_le_bytes());
            h.extend([0xff; 8]);
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(20u16.to_le_bytes());
            h.extend(name.as_bytes());
            h.extend(1u16.to_le_bytes());
            h.extend(16u16.to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend(size.to_le_bytes());
            h
        };
        self.out.write_all(&head(0, 0))?;
        let (mut crc, mut size, mut buf) = (flate2::Crc::new(), 0u64, vec![0; 1 << 18]);
        loop {
            let n = from.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
            size += n as u64;
            self.out.write_all(&buf[..n])?;
        }
        let end = self.out.stream_position()?;
        self.out.seek(SeekFrom::Start(offset))?;
        self.out.write_all(&head(crc.sum(), size))?;
        self.out.seek(SeekFrom::Start(end))?;
        self.entries.push(Entry { name: name.into(), crc: crc.sum(), size, packed: size, offset, method: 0 });
        Ok(())
    }

    fn finish(mut self) -> std::io::Result<()> {
        let start = self.out.stream_position()?;
        for e in &self.entries {
            let mut extra = Vec::new();
            for v in [e.size, e.packed, e.offset] {
                if v >= BIG {
                    extra.extend(v.to_le_bytes());
                }
            }
            if !extra.is_empty() {
                let len = extra.len() as u16;
                extra.splice(0..0, [1u16.to_le_bytes(), len.to_le_bytes()].concat());
            }
            let mut h = Vec::new();
            h.extend(0x0201_4b50u32.to_le_bytes());
            for v in [45u16, 45, 0x0800, 0, 0, 0x21] {
                h.extend(v.to_le_bytes());
            }
            h.extend(e.crc.to_le_bytes());
            h.extend((e.packed.min(BIG) as u32).to_le_bytes());
            h.extend((e.size.min(BIG) as u32).to_le_bytes());
            for v in [e.name.len() as u16, extra.len() as u16, 0, 0, 0] {
                h.extend(v.to_le_bytes());
            }
            h.extend(0u32.to_le_bytes());
            h.extend((e.offset.min(BIG) as u32).to_le_bytes());
            h.extend(e.name.as_bytes());
            h.extend(extra);
            self.out.write_all(&h)?;
        }
        let end = self.out.stream_position()?;
        let (n, size) = (self.entries.len() as u64, end - start);
        if n >= 0xffff || start >= BIG || size >= BIG {
            let mut h = Vec::new();
            h.extend(0x0606_4b50u32.to_le_bytes());
            h.extend(44u64.to_le_bytes());
            h.extend([45, 0, 45, 0]);
            h.extend([0; 8]);
            for v in [n, n, size, start] {
                h.extend(v.to_le_bytes());
            }
            h.extend(0x0706_4b50u32.to_le_bytes());
            h.extend(0u32.to_le_bytes());
            h.extend(end.to_le_bytes());
            h.extend(1u32.to_le_bytes());
            self.out.write_all(&h)?;
        }
        let mut h = Vec::new();
        h.extend(0x0605_4b50u32.to_le_bytes());
        h.extend([0; 4]);
        for _ in 0..2 {
            h.extend((n.min(0xffff) as u16).to_le_bytes());
        }
        h.extend((size.min(BIG) as u32).to_le_bytes());
        h.extend((start.min(BIG) as u32).to_le_bytes());
        h.extend([0; 2]);
        self.out.write_all(&h)?;
        self.out.into_inner().map_err(|e| e.into_error())?.sync_all()
    }
}

/// Little-endian numbers out of a header; anything past its end is an error, never a panic.
fn u16_at(b: &[u8], i: usize) -> std::io::Result<u16> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| bad("damaged"))
}
fn u32_at(b: &[u8], i: usize) -> std::io::Result<u32> {
    Ok(u32::from(u16_at(b, i)?) | u32::from(u16_at(b, i + 2)?) << 16)
}
fn u64_at(b: &[u8], i: usize) -> std::io::Result<u64> {
    Ok(u64::from(u32_at(b, i)?) | u64::from(u32_at(b, i + 4)?) << 32)
}

struct ZipReader {
    f: BufReader<File>,
    entries: BTreeMap<String, Entry>,
}

impl ZipReader {
    fn open(mut file: File) -> std::io::Result<ZipReader> {
        let len = file.metadata()?.len();
        // The end record is last, before a comment of up to 64 KB.
        let tail_at = len.saturating_sub(22 + 0xffff + 20);
        file.seek(SeekFrom::Start(tail_at))?;
        let mut tail = Vec::new();
        (&mut file).take(len - tail_at).read_to_end(&mut tail)?;
        let i = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(|| bad("not a zip file"))?;
        let (mut n, mut size, mut start) = (u64::from(u16_at(&tail, i + 10)?), u64::from(u32_at(&tail, i + 12)?), u64::from(u32_at(&tail, i + 16)?));
        if i >= 20 && tail[i - 20..].starts_with(b"PK\x06\x07") {
            file.seek(SeekFrom::Start(u64_at(&tail, i - 12)?))?;
            let mut h = [0; 56];
            file.read_exact(&mut h)?;
            if !h.starts_with(b"PK\x06\x06") {
                return Err(bad("damaged"));
            }
            (n, size, start) = (u64_at(&h, 32)?, u64_at(&h, 40)?, u64_at(&h, 48)?);
        }
        if start.checked_add(size).is_none_or(|e| e > len) || size > 64 << 20 {
            return Err(bad("damaged"));
        }
        file.seek(SeekFrom::Start(start))?;
        let mut dir = Vec::new();
        (&mut file).take(size).read_to_end(&mut dir)?;
        let (mut entries, mut i) = (BTreeMap::new(), 0);
        for _ in 0..n {
            if u32_at(&dir, i)? != 0x0201_4b50 {
                return Err(bad("damaged"));
            }
            let (method, crc) = (u16_at(&dir, i + 10)?, u32_at(&dir, i + 16)?);
            let (mut packed, mut size, mut offset) = (u64::from(u32_at(&dir, i + 20)?), u64::from(u32_at(&dir, i + 24)?), u64::from(u32_at(&dir, i + 42)?));
            let (a, b, c) = (usize::from(u16_at(&dir, i + 28)?), usize::from(u16_at(&dir, i + 30)?), usize::from(u16_at(&dir, i + 32)?));
            let name = dir.get(i + 46..i + 46 + a).ok_or_else(|| bad("damaged"))?;
            let extra = dir.get(i + 46 + a..i + 46 + a + b).ok_or_else(|| bad("damaged"))?;
            let mut x = 0;
            while x + 4 <= extra.len() {
                let (id, l) = (u16_at(extra, x)?, usize::from(u16_at(extra, x + 2)?));
                if id == 1 {
                    let mut at = x + 4;
                    for v in [&mut size, &mut packed, &mut offset] {
                        if *v == BIG {
                            *v = u64_at(extra, at)?;
                            at += 8;
                        }
                    }
                }
                x += 4 + l;
            }
            let name = String::from_utf8_lossy(name).replace('\\', "/");
            // Packed again as a folder: "My board/board.json" is found as "board.json".
            let short = match name.split_once('/') {
                Some((top, rest)) if top != "assets" && top != "boards" && (rest == "board.json" || rest.starts_with("assets/") || rest.starts_with("boards/")) => rest.to_string(),
                _ => name,
            };
            entries.insert(short.clone(), Entry { name: short, crc, size, packed, offset, method });
            i += 46 + a + b + c;
        }
        Ok(ZipReader { f: BufReader::new(file), entries })
    }

    /// The ids of the sub-boards in it.
    fn sub_boards(&self) -> Vec<String> {
        self.entries.keys().filter_map(|n| n.strip_prefix("boards/")?.strip_suffix("/board.json")).filter(|id| !id.contains('/') && !id.is_empty()).map(String::from).collect()
    }

    fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// Unpacks one entry; never more than it says it holds, nor more than `max`.
    fn read(&mut self, name: &str, max: u64, to: &mut dyn Write) -> std::io::Result<()> {
        let e = self.entries.get(name).ok_or_else(|| bad(&format!("no {name} in it")))?;
        if e.size > max {
            return Err(bad(&format!("too large (at most {} MB)", max >> 20)));
        }
        self.f.seek(SeekFrom::Start(e.offset))?;
        let mut h = [0; 30];
        self.f.read_exact(&mut h)?;
        if !h.starts_with(b"PK\x03\x04") {
            return Err(bad("damaged"));
        }
        self.f.seek(SeekFrom::Current(i64::from(u16_at(&h, 26)?) + i64::from(u16_at(&h, 28)?)))?;
        let packed = (&mut self.f).take(e.packed);
        let mut from: Box<dyn Read> = match e.method {
            0 => Box::new(packed),
            8 => Box::new(flate2::read::DeflateDecoder::new(packed)),
            _ => return Err(bad("packed in a way Recolo doesn't know; pack it as an ordinary zip")),
        };
        let (mut crc, mut size, mut buf) = (flate2::Crc::new(), 0u64, vec![0; 1 << 18]);
        loop {
            let n = from.read(&mut buf)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > e.size {
                return Err(bad("damaged"));
            }
            crc.update(&buf[..n]);
            to.write_all(&buf[..n])?;
        }
        if size != e.size || crc.sum() != e.crc {
            return Err(bad("damaged or cut off"));
        }
        to.flush()
    }
}

/// Whether a file looks like an exported board (by its name).
pub fn is_bundle(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case(BUNDLE_EXT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AiRule, Kind, NewPin};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture, but it starts like one";

    fn store() -> (tempfile::TempDir, Store) {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(d.path()).unwrap();
        (d, s)
    }

    /// A board with a note, a picture, a folder, a string, something in the trash, shared with AI.
    fn sample(s: &Store) -> Board {
        let id = s.create("Trip: Oslo / Bergen").unwrap().id;
        let asset = s.import_asset(&id, "Fjörd.png", PNG).unwrap();
        s.update(&id, |b| {
            let n = b.add_pin(NewPin { kind: Some(Kind::Note), text: "pack ☂".into(), ..Default::default() })?;
            let p = b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), ..Default::default() })?;
            b.make_folder("Photos", &[p.id.clone()], None)?;
            b.connect(&n.id, &p.id, Some("why".into()))?;
            let gone = b.add_pin(NewPin { kind: Some(Kind::Note), text: "SECRET".into(), ..Default::default() })?;
            b.trash_pins(&[gone.id], "app")?;
            b.set_ai(&n.id, AiRule::Hidden)?;
            b.set_ai_share(true);
            Ok(())
        })
        .unwrap()
        .0
    }

    #[test]
    fn a_board_survives_the_trip_and_leaves_its_trash_behind() {
        let (d, s) = store();
        let b = sample(&s);
        let f = d.path().join(bundle_name(&b.name));
        assert!(f.ends_with("Trip Oslo Bergen.recolo"), "{f:?}");
        assert_eq!(s.export(&b.id, &f).unwrap(), Exported { missing: 0 });
        assert!(!String::from_utf8_lossy(&fs::read(&f).unwrap()).contains("SECRET"));

        let (_d2, other) = store();
        let got = other.import(&f, u64::MAX).unwrap();
        assert_eq!((got.name.as_str(), got.id.as_str()), (b.name.as_str(), b.id.as_str()));
        assert_eq!((&got.pins, &got.edges), (&b.pins, &b.edges));
        assert!(!got.ai_share && got.trash.is_empty());
        let asset = got.pins.iter().find_map(|p| p.asset.clone()).unwrap();
        assert_eq!(fs::read(other.asset_path(&got.id, &asset).unwrap()).unwrap(), PNG);

        // Beside the original: a new board, nothing overwritten.
        let twice = s.import(&f, u64::MAX).unwrap();
        assert_eq!(twice.name, format!("{} (2)", b.name));
        assert_ne!(twice.id, b.id);
        assert_eq!(s.list().unwrap().len(), 2);
    }

    #[test]
    fn sub_boards_come_along_and_linked_boards_do_not() {
        let (d, s) = store();
        let main = s.create("House").unwrap().id;
        let other = s.create("Work").unwrap().id;
        let sub = crate::ops::make_sub_board(&s, &main, "Kitchen", Some(0.0), Some(0.0), None, "app").unwrap().pin.unwrap().board_ref().unwrap().to_string();
        let deep = crate::ops::make_sub_board(&s, &sub, "Drawer", None, None, None, "app").unwrap().pin.unwrap().board_ref().unwrap().to_string();
        let asset = s.import_asset(&deep, "fork.png", PNG).unwrap();
        s.update(&deep, |b| b.add_pin(NewPin { kind: Some(Kind::Image), asset: Some(asset.clone()), ..Default::default() })).unwrap();
        s.update(&main, |b| b.add_pin(NewPin { kind: Some(Kind::Link), url: Some(format!("{BOARD_URL}{other}")), ..Default::default() })).unwrap();
        // A loop is refused, and a removed pin puts the board back into the list.
        assert!(s.set_sub_of(&main, Some(&deep)).is_err());
        let sub_of = |s: &Store, id: &str| s.list().unwrap().into_iter().find(|b| b.id == id).unwrap().sub_of;
        assert_eq!((sub_of(&s, &sub), sub_of(&s, &deep), sub_of(&s, &other)), (Some(main.clone()), Some(sub.clone()), None));

        let f = d.path().join("house.recolo");
        s.export(&main, &f).unwrap();
        let got = s.import(&f, u64::MAX).unwrap();
        assert_eq!((got.name.as_str(), s.list().unwrap().len()), ("House (2)", 7));
        let refs: Vec<&str> = got.pins.iter().filter_map(|p| p.board_ref()).collect();
        assert_eq!(refs[1], other, "a linked board stays the same one");
        let k = s.load(refs[0]).unwrap();
        assert_ne!(k.id, sub);
        assert_eq!((k.name.as_str(), k.sub_of.as_deref()), ("Kitchen", Some(got.id.as_str())));
        let dr = s.load(k.pins[0].board_ref().unwrap()).unwrap();
        assert!(dr.id != deep && dr.sub_of.as_ref() == Some(&k.id) && s.asset_path(&dr.id, &asset).is_some());

        let p = s.peek(&main).unwrap();
        assert_eq!((p.pins, p.items.len(), p.name.as_str()), (2, 2, "House"));
        let pin = s.load(&main).unwrap().pins[0].id.clone();
        s.update(&main, |b| b.trash_pins(&[pin], "app")).unwrap();
        assert_eq!(sub_of(&s, &sub), None);
    }

    #[test]
    fn a_picture_that_is_not_here_is_reported() {
        let (d, s) = store();
        let b = sample(&s);
        fs::remove_dir_all(s.assets_dir(&b.id)).unwrap();
        let f = d.path().join("x.recolo");
        assert_eq!(s.export(&b.id, &f).unwrap().missing, 1);
        assert!(s.import(&f, u64::MAX).is_ok());
    }

    #[test]
    fn broken_and_hostile_files_are_refused_without_leftovers() {
        let (d, s) = store();
        let b = sample(&s);
        let f = d.path().join("x.recolo");
        s.export(&b.id, &f).unwrap();
        let good = fs::read(&f).unwrap();
        // Cut off, or with a byte changed: an error (or, for bytes nobody reads, still fine), never a panic.
        // (The last two bytes only say that there's no comment.)
        for i in (0..good.len() - 2).step_by(7) {
            fs::write(&f, &good[..i]).unwrap();
            assert!(s.import(&f, u64::MAX).is_err(), "cut at {i}");
        }
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0xff;
            fs::write(&f, &bad).unwrap();
            if let Ok(b) = s.import(&f, u64::MAX) {
                fs::remove_dir_all(s.board_dir(&b.id)).unwrap();
            }
        }
        // Too large for this server.
        fs::write(&f, &good).unwrap();
        assert!(s.import(&f, 10).unwrap_err().0.contains("too large"));
        // Names that point out of the board's folder.
        let mut evil = b.clone();
        for p in evil.pins.iter_mut().filter(|p| p.asset.is_some()) {
            p.asset = Some("../../evil.png".into());
        }
        let mut z = ZipWriter::new(File::create(&f).unwrap());
        z.add("board.json", &mut serde_json::to_vec(&evil).unwrap().as_slice()).unwrap();
        z.add("assets/../../evil.png", &mut &PNG[..]).unwrap();
        z.finish().unwrap();
        let got = s.import(&f, u64::MAX).unwrap();
        assert!(got.pins.iter().all(|p| p.asset.is_none()));
        assert!(!d.path().join("evil.png").exists() && !d.path().join("boards/evil.png").exists());
        let left: Vec<_> = fs::read_dir(d.path().join("boards")).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
        assert!(left.is_empty(), "{left:?}");
    }
}

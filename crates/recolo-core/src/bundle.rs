//! Boards as single files (`.recolo`), for keeping a copy or handing a board to someone.
//!
//! It's an ordinary zip with the same layout as a board's folder, so any archive program opens it:
//!
//! ```text
//! board.json
//! assets/<picture or file>
//! ```
//!
//! Only what the board shows goes in: not its trash, and not whether it's shared with AI (whoever
//! imports a board decides that anew).

use crate::{name_fingerprint, now_ms, slug, write_atomic, Board, Error, Result, Store};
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
        let mut b = self.load(id)?;
        b.trash.clear();
        b.deleted.clear();
        b.ai_share = false;
        let mut done = Exported::default();
        let tmp = to.with_file_name(format!(".{}.{}.tmp", to.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), std::process::id()));
        let at = |e: std::io::Error| Error(format!("{}: {e}", to.display()));
        let result = (|| {
            let mut z = ZipWriter::new(File::create(&tmp).map_err(at)?);
            z.add("board.json", &mut serde_json::to_vec_pretty(&b)?.as_slice()).map_err(at)?;
            let files: BTreeSet<&str> = b.pins.iter().filter_map(|p| p.asset.as_deref()).collect();
            for f in files {
                match self.asset_path(id, f) {
                    Some(p) => z.add(&format!("assets/{f}"), &mut File::open(p)?).map_err(at)?,
                    None => done.missing += 1,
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

    /// Makes a new board from an exported file. `max_file`: the largest picture or file taken.
    pub fn import(&self, from: &Path, max_file: u64) -> Result<Board> {
        let not_one = |why: &str| Error(format!("this isn't an exported board ({why})"));
        let file = File::open(from).map_err(|e| Error(format!("{}: {e}", from.display())))?;
        let mut z = ZipReader::open(file).map_err(|e| not_one(&e.to_string()))?;
        let mut json = Vec::new();
        z.read("board.json", MAX_JSON, &mut json).map_err(|e| not_one(&e.to_string()))?;
        let mut b: Board = serde_json::from_slice(&json).map_err(|e| not_one(&format!("board.json: {e}")))?;

        // Built beside the boards (names with a dot aren't listed), then moved into place at once.
        let tmp = self.board_dir(&format!(".import-{}-{}", std::process::id(), now_ms()));
        fs::create_dir_all(tmp.join("assets"))?;
        let result = (|| {
            let mut names: BTreeMap<String, Option<String>> = BTreeMap::new();
            for p in &mut b.pins {
                let Some(a) = p.asset.clone() else { continue };
                if !names.contains_key(&a) {
                    let safe = !a.is_empty() && !a.starts_with('.') && !a.contains(['/', '\\']);
                    let got = if safe { self.unpack_asset(&mut z, &tmp, &a, max_file)? } else { None };
                    names.insert(a.clone(), got);
                }
                // Not in the file: the pin keeps the name, and shows that its picture is missing.
                match names.get(&a) {
                    Some(Some(n)) => p.asset = Some(n.clone()),
                    _ if a.contains(['/', '\\']) || a.starts_with('.') => p.asset = None,
                    _ => {}
                }
            }
            let taken: BTreeSet<String> = self.list()?.into_iter().map(|b| b.name.to_lowercase()).collect();
            let name = if b.name.trim().is_empty() { "Imported board".to_string() } else { b.name.trim().to_string() };
            b.name = name.clone();
            let mut n = 2;
            while taken.contains(&b.name.to_lowercase()) {
                b.name = format!("{name} ({n})");
                n += 1;
            }
            b.rev = 1;
            b.updated = now_ms();
            b.meta_updated = b.updated;
            b.ai_share = false;
            b.trash.clear();
            b.deleted.clear();
            b.repair();
            let base = slug(&b.name);
            let mut n = 1;
            loop {
                b.id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
                n += 1;
                let dir = self.board_dir(&b.id);
                if dir.exists() {
                    continue;
                }
                write_atomic(&tmp.join("board.json"), &serde_json::to_vec_pretty(&b)?)?;
                fs::rename(&tmp, dir)?;
                return Ok(b);
            }
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&tmp);
        }
        result
    }

    /// One picture or file out of an exported board; the name it has now. `None`: it isn't in there.
    fn unpack_asset(&self, z: &mut ZipReader, dir: &Path, name: &str, max: u64) -> Result<Option<String>> {
        let entry = format!("assets/{name}");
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
                Some((top, rest)) if top != "assets" && (rest == "board.json" || rest.starts_with("assets/")) => rest.to_string(),
                _ => name,
            };
            entries.insert(short.clone(), Entry { name: short, crc, size, packed, offset, method });
            i += 46 + a + b + c;
        }
        Ok(ZipReader { f: BufReader::new(file), entries })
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

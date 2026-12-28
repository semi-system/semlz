use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

use im_media::MediaCache;

const KEY: [u8; 32] = [7; 32];

fn up_to(bytes: u64) -> Arc<AtomicU64> {
    Arc::new(AtomicU64::new(bytes))
}

#[test]
fn what_was_stored_comes_back_only_for_its_address() {
    let folder = tempfile::tempdir().unwrap();
    let cache = MediaCache::new(&folder.path().join("media"), &KEY, up_to(1 << 20));
    assert_eq!(cache.get("a"), None);
    cache.put("a", b"one").unwrap();
    cache.put("b", b"two").unwrap();
    cache.put("a", b"three").unwrap();
    assert_eq!(cache.get("a").as_deref(), Some(&b"three"[..]));
    let again = MediaCache::new(&folder.path().join("media"), &KEY, up_to(1 << 20));
    assert_eq!(again.get("b").as_deref(), Some(&b"two"[..]));
    let other = MediaCache::new(&folder.path().join("media"), &[8; 32], up_to(1 << 20));
    assert_eq!(other.get("b"), None);
}

#[test]
fn neither_content_nor_address_can_be_read_on_disk() {
    let folder = tempfile::tempdir().unwrap();
    let cache = MediaCache::new(folder.path(), &KEY, up_to(1 << 20));
    cache
        .put("https://p.zdn.vn/bi-mat.jpg", b"noi dung bi mat")
        .unwrap();
    let file = fs::read_dir(folder.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert!(!file.file_name().to_string_lossy().contains("bi-mat"));
    let bytes = fs::read(file.path()).unwrap();
    for secret in [&b"noi dung"[..], b"zdn.vn"] {
        assert!(!bytes.windows(secret.len()).any(|part| part == secret));
    }
}

#[test]
fn a_damaged_or_swapped_file_counts_as_missing() {
    let folder = tempfile::tempdir().unwrap();
    let cache = MediaCache::new(folder.path(), &KEY, up_to(1 << 20));
    let only = || {
        fs::read_dir(folder.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path()
    };
    for damage in [0, 3, 20, 40] {
        cache.put("a", &[1; 100]).unwrap();
        let bytes = fs::read(only()).unwrap();
        fs::write(only(), &bytes[..damage]).unwrap();
        assert_eq!(cache.get("a"), None, "cut to {damage}");
        assert_eq!(cache.size(), 0);
    }
}

#[test]
fn the_least_recently_used_goes_first() {
    let folder = tempfile::tempdir().unwrap();
    let cache = MediaCache::new(folder.path(), &KEY, up_to(10_000));
    let mut time = SystemTime::now() - Duration::from_secs(1000);
    for name in ["a", "b", "c"] {
        cache.put(name, &[1; 3000]).unwrap();
        // Clocks of file systems are coarse, so the order is made certain.
        for entry in fs::read_dir(folder.path()).unwrap().flatten() {
            let file = fs::File::options().append(true).open(entry.path()).unwrap();
            if file.metadata().unwrap().modified().unwrap()
                > SystemTime::now() - Duration::from_secs(500)
            {
                file.set_modified(time).unwrap();
            }
        }
        time += Duration::from_secs(10);
    }
    assert!(cache.get("a").is_some(), "used now, so the newest");
    cache.put("d", &[1; 3000]).unwrap();
    let left: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .filter(|name| cache.get(name).is_some())
        .collect();
    assert_eq!(left, ["a", "d"], "down to nine tenths");
    assert!(cache.size() <= 9000);
    cache.clear();
    assert_eq!((cache.size(), cache.get("a")), (0, None));
}

#[test]
fn a_lower_limit_makes_room_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let limit = up_to(1 << 20);
    let cache = MediaCache::new(folder.path(), &KEY, limit.clone());
    for name in ["a", "b", "c", "d"] {
        cache.put(name, &[1; 3000]).unwrap();
    }
    cache.trim();
    assert!(cache.size() > 12_000, "there is room enough");
    limit.store(8000, Relaxed);
    cache.trim();
    assert!((3000..=7200).contains(&cache.size()), "{}", cache.size());
    limit.store(1 << 20, Relaxed);
    cache.put("e", &[1; 9000]).unwrap();
    assert!(cache.get("e").is_some());
}

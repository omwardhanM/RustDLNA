use crate::config::{MediaFilters, SharedEntry};
use crate::library::mime::{MediaKind, SubtitleTypeInfo, classify_media, classify_subtitle};
use crate::library::{ChildRef, ContainerNode, MediaItem, MediaLibrary, ROOT_ID, SubtitleTrack};
use crate::state::LibraryCounts;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Builds a fresh `MediaLibrary` snapshot from the configured shared entries and filters.
pub fn scan_library(
    entries: &[SharedEntry],
    filters: &MediaFilters,
    prev_update_id: u32,
) -> MediaLibrary {
    let mut lib = MediaLibrary {
        system_update_id: prev_update_id.wrapping_add(1).max(1),
        ..MediaLibrary::default()
    };

    let mut used_ids: HashSet<String> = HashSet::new();
    used_ids.insert(ROOT_ID.to_string());
    let mut subtitles_by_path: HashMap<PathBuf, SubtitleTrack> = HashMap::new();

    let mut entry_counts = Vec::with_capacity(entries.len());
    let mut entry_node_ids = Vec::with_capacity(entries.len());

    for (idx, entry) in entries.iter().enumerate() {
        let (node_id, count) = match entry {
            SharedEntry::Folder { path } => {
                if path.is_dir() {
                    let (cid, c) = scan_root_folder(
                        &mut lib,
                        &mut used_ids,
                        &mut subtitles_by_path,
                        path,
                        idx,
                        filters,
                    );
                    (Some(cid), c)
                } else {
                    (None, 0)
                }
            }
            SharedEntry::File { path } => {
                if path.is_file() {
                    if let Some(iid) = scan_single_file(
                        &mut lib,
                        &mut used_ids,
                        &mut subtitles_by_path,
                        ROOT_ID,
                        path,
                        idx,
                        filters,
                    ) {
                        (Some(iid), 1)
                    } else {
                        (None, 0)
                    }
                } else {
                    (None, 0)
                }
            }
        };
        entry_node_ids.push(node_id);
        entry_counts.push(count);
    }

    // Sort root children: folders first (alphabetically), then standalone items.
    if let Some(mut root) = lib.containers.remove(ROOT_ID) {
        let containers = &lib.containers;
        let items = &lib.items;
        root.children.sort_by(|a, b| match (a, b) {
            (ChildRef::Container(ca), ChildRef::Container(cb)) => {
                let ta = containers
                    .get(ca)
                    .map(|c| c.title.to_lowercase())
                    .unwrap_or_default();
                let tb = containers
                    .get(cb)
                    .map(|c| c.title.to_lowercase())
                    .unwrap_or_default();
                ta.cmp(&tb)
            }
            (ChildRef::Container(_), ChildRef::Item(_)) => std::cmp::Ordering::Less,
            (ChildRef::Item(_), ChildRef::Container(_)) => std::cmp::Ordering::Greater,
            (ChildRef::Item(ia), ChildRef::Item(ib)) => {
                let ta = items
                    .get(ia)
                    .map(|i| i.title.to_lowercase())
                    .unwrap_or_default();
                let tb = items
                    .get(ib)
                    .map(|i| i.title.to_lowercase())
                    .unwrap_or_default();
                ta.cmp(&tb)
            }
        });
        lib.containers.insert(ROOT_ID.to_string(), root);
    }

    let (videos, audio, images, subtitles) = lib.kind_stats();
    lib.entry_node_ids = entry_node_ids;
    lib.counts = LibraryCounts {
        videos,
        audio,
        images,
        subtitles,
        entry_counts,
    };

    lib
}

fn scan_root_folder(
    lib: &mut MediaLibrary,
    used_ids: &mut HashSet<String>,
    subtitles_by_path: &mut HashMap<PathBuf, SubtitleTrack>,
    root_path: &Path,
    entry_idx: usize,
    filters: &MediaFilters,
) -> (String, usize) {
    let title = root_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_path.display().to_string());

    let cid = unique_id(
        used_ids,
        "c",
        &format!("{entry_idx}:{}", root_path.display()),
    );
    lib.containers.insert(
        cid.clone(),
        ContainerNode {
            id: cid.clone(),
            parent_id: ROOT_ID.to_string(),
            title,
            children: Vec::new(),
        },
    );

    let mut visited_dirs = HashSet::new();
    let count = scan_directory_recursive(
        lib,
        used_ids,
        subtitles_by_path,
        &cid,
        root_path,
        filters,
        &mut visited_dirs,
    );

    if let Some(root) = lib.containers.get_mut(ROOT_ID) {
        root.children.push(ChildRef::Container(cid.clone()));
    }

    (cid, count)
}

fn scan_directory_recursive(
    lib: &mut MediaLibrary,
    used_ids: &mut HashSet<String>,
    subtitles_by_path: &mut HashMap<PathBuf, SubtitleTrack>,
    parent_cid: &str,
    dir: &Path,
    filters: &MediaFilters,
    visited_dirs: &mut HashSet<PathBuf>,
) -> usize {
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !visited_dirs.insert(canonical) {
        return 0;
    }

    let Ok(read_dir) = fs::read_dir(dir) else {
        return 0;
    };

    let mut subdirs: Vec<(String, PathBuf)> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();

    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            subdirs.push((name, path));
        } else if meta.is_file() {
            files.push(path);
        }
    }

    subdirs.sort_by_cached_key(|a| a.0.to_lowercase());
    files.sort_by_cached_key(|a| {
        a.file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });

    let subtitles_in_dir = if filters.subtitles {
        collect_dir_subtitles(&files)
    } else {
        Vec::new()
    };

    let mut total_items = 0usize;
    let mut child_refs: Vec<ChildRef> = Vec::new();

    // Recurse subdirectories first; omit completely empty folders.
    for (name, subdir_path) in subdirs {
        let sub_cid = unique_id(
            used_ids,
            "c",
            &format!("{parent_cid}:{}", subdir_path.display()),
        );
        lib.containers.insert(
            sub_cid.clone(),
            ContainerNode {
                id: sub_cid.clone(),
                parent_id: parent_cid.to_string(),
                title: name,
                children: Vec::new(),
            },
        );

        let sub_count = scan_directory_recursive(
            lib,
            used_ids,
            subtitles_by_path,
            &sub_cid,
            &subdir_path,
            filters,
            visited_dirs,
        );

        if sub_count > 0 {
            child_refs.push(ChildRef::Container(sub_cid));
            total_items += sub_count;
        } else {
            lib.containers.remove(&sub_cid);
        }
    }

    // Index media files in this directory
    for file_path in files {
        if let Some(item_id) = index_media_file(
            lib,
            used_ids,
            subtitles_by_path,
            parent_cid,
            &file_path,
            filters,
            &subtitles_in_dir,
        ) {
            child_refs.push(ChildRef::Item(item_id));
            total_items += 1;
        }
    }

    if let Some(parent) = lib.containers.get_mut(parent_cid) {
        parent.children = child_refs;
    }

    total_items
}

fn scan_single_file(
    lib: &mut MediaLibrary,
    used_ids: &mut HashSet<String>,
    subtitles_by_path: &mut HashMap<PathBuf, SubtitleTrack>,
    parent_cid: &str,
    file_path: &Path,
    entry_idx: usize,
    filters: &MediaFilters,
) -> Option<String> {
    let dir_subtitles = if filters.subtitles {
        file_path
            .parent()
            .and_then(|p| fs::read_dir(p).ok())
            .map(|rd| {
                let sibling_paths: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect();
                collect_dir_subtitles(&sibling_paths)
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    if let Some(item_id) = index_media_file(
        lib,
        used_ids,
        subtitles_by_path,
        &format!("{parent_cid}:{entry_idx}"),
        file_path,
        filters,
        &dir_subtitles,
    ) {
        // Fix parent_id to actual container ID
        if let Some(item) = lib.items.get_mut(&item_id) {
            item.parent_id = parent_cid.to_string();
        }
        if let Some(parent) = lib.containers.get_mut(parent_cid) {
            parent.children.push(ChildRef::Item(item_id.clone()));
        }
        return Some(item_id);
    }

    None
}

fn index_media_file(
    lib: &mut MediaLibrary,
    used_ids: &mut HashSet<String>,
    subtitles_by_path: &mut HashMap<PathBuf, SubtitleTrack>,
    id_scope: &str,
    path: &Path,
    filters: &MediaFilters,
    dir_subtitles: &[(String, PathBuf, SubtitleTypeInfo)],
) -> Option<String> {
    let info = classify_media(path)?;
    let allowed = match info.kind {
        MediaKind::Video => filters.video,
        MediaKind::Audio => filters.audio,
        MediaKind::Image => filters.images,
    };
    if !allowed {
        return None;
    }

    let meta = fs::metadata(path).ok()?;
    let filename = path.file_name()?.to_string_lossy().into_owned();
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| filename.clone());

    let matched_subtitles = if info.kind == MediaKind::Video && filters.subtitles {
        match_subtitles_for_video(lib, used_ids, subtitles_by_path, path, dir_subtitles)
    } else {
        Vec::new()
    };

    let item_id = unique_id(used_ids, "m", &format!("{id_scope}:{}", path.display()));
    lib.items.insert(
        item_id.clone(),
        MediaItem {
            id: item_id.clone(),
            parent_id: id_scope.to_string(),
            title,
            filename,
            path: path.to_path_buf(),
            size_bytes: meta.len(),
            info,
            subtitles: matched_subtitles,
        },
    );

    Some(item_id)
}

fn collect_dir_subtitles(files: &[PathBuf]) -> Vec<(String, PathBuf, SubtitleTypeInfo)> {
    let mut subs = Vec::new();
    for path in files {
        if let Some(info) = classify_subtitle(path)
            && let Some(stem) = path.file_stem()
        {
            subs.push((stem.to_string_lossy().to_lowercase(), path.clone(), info));
        }
    }
    subs
}

fn match_subtitles_for_video(
    lib: &mut MediaLibrary,
    used_ids: &mut HashSet<String>,
    subtitles_by_path: &mut HashMap<PathBuf, SubtitleTrack>,
    video_path: &Path,
    dir_subtitles: &[(String, PathBuf, SubtitleTypeInfo)],
) -> Vec<SubtitleTrack> {
    let Some(video_stem) = video_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
    else {
        return Vec::new();
    };
    let dot_prefix = format!("{video_stem}.");

    let mut matched = Vec::new();
    for (sub_stem, sub_path, sub_info) in dir_subtitles {
        if sub_stem == &video_stem || sub_stem.starts_with(&dot_prefix) {
            if let Some(existing) = subtitles_by_path.get(sub_path) {
                matched.push(existing.clone());
                continue;
            }
            let filename = sub_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("subtitle.{}", sub_info.ext));
            let sub_id = unique_id(used_ids, "s", &sub_path.display().to_string());
            let track = SubtitleTrack {
                id: sub_id.clone(),
                path: sub_path.clone(),
                filename,
                info: *sub_info,
            };
            lib.subtitles.insert(sub_id, track.clone());
            subtitles_by_path.insert(sub_path.clone(), track.clone());
            matched.push(track);
        }
    }

    // Prefer exact stem matches and `.srt` first for TVs that only inspect the first subtitle entry.
    matched.sort_by(|a, b| {
        let a_exact = a
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase() == video_stem)
            .unwrap_or(false);
        let b_exact = b
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase() == video_stem)
            .unwrap_or(false);
        let a_srt = a.info.ext == "srt";
        let b_srt = b.info.ext == "srt";
        b_exact
            .cmp(&a_exact)
            .then_with(|| b_srt.cmp(&a_srt))
            .then_with(|| a.filename.cmp(&b.filename))
    });

    matched
}

fn unique_id(used: &mut HashSet<String>, prefix: &str, key: &str) -> String {
    let mut hash = fnv1a_64(key.as_bytes());
    loop {
        let candidate = format!("{prefix}_{hash:016x}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        hash = hash.wrapping_add(1);
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_folder_and_matches_sidecar_subtitles() {
        let base = std::env::temp_dir().join(format!("rustdlna_scan_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let sub_dir = base.join("Movies");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::write(sub_dir.join("Alpha.mkv"), b"fake video data").unwrap();
        fs::write(
            sub_dir.join("Alpha.en.srt"),
            b"1\n00:00:01,000 --> 00:00:02,000\nHi\n",
        )
        .unwrap();
        fs::write(
            sub_dir.join("Alpha.srt"),
            b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
        )
        .unwrap();
        fs::write(sub_dir.join("Other.txt"), b"ignore").unwrap();

        let entries = vec![SharedEntry::Folder { path: base.clone() }];
        let lib = scan_library(&entries, &MediaFilters::default(), 0);

        assert_eq!(lib.entry_node_ids.len(), 1);
        assert!(lib.entry_node_ids[0].is_some());
        assert_eq!(lib.items.len(), 1);
        let item = lib.items.values().next().unwrap();
        assert_eq!(item.title, "Alpha");
        assert_eq!(item.subtitles.len(), 2);
        // Exact stem `.srt` sorted first
        assert_eq!(item.subtitles[0].filename, "Alpha.srt");

        // Single file entry also pairs with sibling `.srt` and respects media filters
        let single_entries = vec![SharedEntry::File {
            path: sub_dir.join("Alpha.mkv"),
        }];
        let lib_single = scan_library(&single_entries, &MediaFilters::default(), 1);
        assert_eq!(lib_single.items.len(), 1);
        assert_eq!(lib_single.items.values().next().unwrap().subtitles.len(), 2);

        let no_video = MediaFilters {
            video: false,
            ..MediaFilters::default()
        };
        let lib_filtered = scan_library(&single_entries, &no_video, 2);
        assert_eq!(lib_filtered.items.len(), 0);

        let _ = fs::remove_dir_all(&base);
    }
}

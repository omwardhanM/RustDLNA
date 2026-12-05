pub mod mime;
pub mod scanner;

use crate::library::mime::{MediaKind, MediaTypeInfo, SubtitleTypeInfo};
use crate::state::LibraryCounts;
use std::collections::HashMap;
use std::path::PathBuf;

pub const ROOT_ID: &str = "0";

#[derive(Debug, Clone)]
pub enum ChildRef {
    Container(String),
    Item(String),
}

#[derive(Debug, Clone)]
pub struct ContainerNode {
    pub id: String,
    pub parent_id: String,
    pub title: String,
    pub children: Vec<ChildRef>,
}

#[derive(Debug, Clone)]
pub struct SubtitleTrack {
    pub id: String,
    pub path: PathBuf,
    pub filename: String,
    pub info: SubtitleTypeInfo,
}

#[derive(Debug, Clone)]
pub struct MediaItem {
    pub id: String,
    pub parent_id: String,
    pub title: String,
    pub filename: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub info: MediaTypeInfo,
    pub subtitles: Vec<SubtitleTrack>,
}

#[derive(Debug, Clone)]
pub struct MediaLibrary {
    pub system_update_id: u32,
    pub containers: HashMap<String, ContainerNode>,
    pub items: HashMap<String, MediaItem>,
    pub subtitles: HashMap<String, SubtitleTrack>,
    pub counts: LibraryCounts,
    pub entry_node_ids: Vec<Option<String>>,
}

impl Default for MediaLibrary {
    fn default() -> Self {
        let mut containers = HashMap::new();
        containers.insert(
            ROOT_ID.to_string(),
            ContainerNode {
                id: ROOT_ID.to_string(),
                parent_id: "-1".to_string(),
                title: "Root".to_string(),
                children: Vec::new(),
            },
        );
        Self {
            system_update_id: 1,
            containers,
            items: HashMap::new(),
            subtitles: HashMap::new(),
            counts: LibraryCounts::default(),
            entry_node_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum BrowseNode<'a> {
    Container(&'a ContainerNode),
    Item(&'a MediaItem),
}

pub struct BrowseSlice<'a> {
    pub nodes: Vec<BrowseNode<'a>>,
    pub total_matches: usize,
}

impl MediaLibrary {
    pub fn get_container(&self, id: &str) -> Option<&ContainerNode> {
        self.containers.get(id)
    }

    pub fn get_item(&self, id: &str) -> Option<&MediaItem> {
        self.items.get(id)
    }

    pub fn get_subtitle(&self, id: &str) -> Option<&SubtitleTrack> {
        self.subtitles.get(id)
    }

    pub fn browse_metadata(&self, object_id: &str) -> Option<BrowseNode<'_>> {
        if let Some(c) = self.containers.get(object_id) {
            return Some(BrowseNode::Container(c));
        }
        if let Some(item) = self.items.get(object_id) {
            return Some(BrowseNode::Item(item));
        }
        None
    }

    /// Returns a slice of direct children for `container_id`.
    /// Per UPnP ContentDirectory:1, `requested_count == 0` means return all remaining items.
    pub fn browse_children(
        &self,
        container_id: &str,
        starting_index: usize,
        requested_count: usize,
    ) -> Option<BrowseSlice<'_>> {
        let container = self.containers.get(container_id)?;
        let total_matches = container.children.len();
        if starting_index >= total_matches {
            return Some(BrowseSlice {
                nodes: Vec::new(),
                total_matches,
            });
        }

        let end = if requested_count == 0 {
            total_matches
        } else {
            starting_index
                .saturating_add(requested_count)
                .min(total_matches)
        };

        let mut nodes = Vec::with_capacity(end - starting_index);
        for child_ref in &container.children[starting_index..end] {
            match child_ref {
                ChildRef::Container(cid) => {
                    if let Some(c) = self.containers.get(cid) {
                        nodes.push(BrowseNode::Container(c));
                    }
                }
                ChildRef::Item(iid) => {
                    if let Some(item) = self.items.get(iid) {
                        nodes.push(BrowseNode::Item(item));
                    }
                }
            }
        }

        Some(BrowseSlice {
            nodes,
            total_matches,
        })
    }

    pub fn kind_stats(&self) -> (usize, usize, usize, usize) {
        let mut videos = 0;
        let mut audio = 0;
        let mut images = 0;
        for item in self.items.values() {
            match item.info.kind {
                MediaKind::Video => videos += 1,
                MediaKind::Audio => audio += 1,
                MediaKind::Image => images += 1,
            }
        }
        (videos, audio, images, self.subtitles.len())
    }
}

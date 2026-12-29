//! What a robot sent round others keeps off: what traffic would hold it short of, and no more.
//!
//! A robot that holds a node bars every way to it. One that stands on a link, or beside it,
//! bars that link alone: the node at its end is reached by any other way there is.
//! See ADR-103.

use super::{BTreeSet, LinkKey, WorldContext};

/// A node or a link other robots bar.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Barred {
    Node(String),
    /// By the nodes it leads from and to, as it is driven.
    Link(LinkKey),
}

/// What a robot's way keeps off.
pub(super) type KeepOff = BTreeSet<Barred>;

impl Barred {
    pub(super) const fn node(&self) -> Option<&String> {
        match self {
            Self::Node(node) => Some(node),
            Self::Link(_) => None,
        }
    }

    pub(super) const fn link(&self) -> Option<&LinkKey> {
        match self {
            Self::Node(_) => None,
            Self::Link(link) => Some(link),
        }
    }
}

/// `nodes`, as a way keeps off them.
pub(super) fn off_nodes(nodes: impl IntoIterator<Item = String>) -> KeepOff {
    nodes.into_iter().map(Barred::Node).collect()
}

/// `links`, as a way keeps off them.
pub(super) fn off_links(links: impl IntoIterator<Item = LinkKey>) -> KeepOff {
    links.into_iter().map(Barred::Link).collect()
}

pub(super) fn nodes_of(off: &KeepOff) -> impl Iterator<Item = &String> {
    off.iter().filter_map(Barred::node)
}

pub(super) fn links_of(off: &KeepOff) -> impl Iterator<Item = &LinkKey> {
    off.iter().filter_map(Barred::link)
}

/// Whether a way over the nodes of `route` in turn meets anything of `off`.
pub(super) fn on_its_way(route: &[String], off: &KeepOff) -> bool {
    nodes_of(off).any(|node| route.contains(node))
        || links_of(off)
            .any(|(from, to)| route.windows(2).any(|way| way[0] == *from && way[1] == *to))
}

/// Whether a robot that sets off for `node`, along the link from `from` where it stands on one,
/// keeps off `off` as it does.
pub(super) fn sets_off_clear(node: &str, from: Option<&str>, off: &KeepOff) -> bool {
    let along = |link: &LinkKey| from == Some(link.0.as_str()) && link.1 == node;
    !nodes_of(off).any(|barred| barred == node) && !links_of(off).any(along)
}

impl WorldContext {
    /// The nodes and the links of `off`, by their ids, as a search for a route takes what is
    /// closed. A link the network has no more is none of them.
    pub(super) fn closed_by(&self, off: &KeepOff) -> (Vec<String>, Vec<String>) {
        let nodes = nodes_of(off).cloned().collect();
        let barred: BTreeSet<(&str, &str)> = links_of(off)
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        if barred.is_empty() {
            return (nodes, Vec::new());
        }
        let links = self.graph.links().iter();
        let links = links.filter(|link| barred.contains(&(link.from.as_str(), link.to.as_str())));
        (nodes, links.map(|link| link.id.clone()).collect())
    }
}

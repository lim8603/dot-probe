//! The bundles robots fetch from this fleet, ready to serve. See ADR-087.
//!
//! A robot is told a bundle's identity in its handover and fetches the bytes over
//! HTTPS. The shelf holds the bytes of the current and the reserved layout, made
//! once per hash, so a fetch neither waits on the fleet loop nor rebuilds the bundle;
//! a hash the shelf no longer holds is one robots are no longer told about.

use std::sync::{Arc, PoisonError, RwLock};

use probe_fleet_interface::handover::BundleNotice;
use probe_world::BundleRef;

use crate::robot_handover::LayoutNotices;

/// Where robots fetch a bundle under a fleet's base URL.
#[must_use]
pub fn bundle_path(kind: &str, hash: &str) -> String {
    format!("/files/v1/{kind}/{hash}")
}

#[derive(Debug, Clone)]
struct Held {
    bundle: BundleRef,
    bytes: Arc<[u8]>,
}

#[derive(Debug, Default)]
struct Shelf {
    base_url: Option<String>,
    current: Option<Held>,
    next: Option<Held>,
}

/// The bundles of the current and the reserved layout, shared by the tick that
/// keeps them and the listener that serves them.
#[derive(Debug, Default)]
pub struct BundleShelf {
    shelf: RwLock<Shelf>,
}

impl BundleShelf {
    /// Sets the base URL robots reach this fleet's bundle listener at, e.g.
    /// `https://fleet-a.site:8443`. Without one, notices carry an empty URL: a robot
    /// can still switch on a bundle it already holds, but cannot fetch a new one.
    pub fn set_base_url(&self, base_url: &str) {
        self.write().base_url = Some(base_url.trim_end_matches('/').to_owned());
    }

    /// Holds the bytes of `current` and `next`, and nothing else. `make` gives the
    /// bytes of a hash; it is called only for a hash not held yet, and a bundle it
    /// cannot make is not held.
    pub fn refresh(
        &self,
        current: Option<&BundleRef>,
        next: Option<&BundleRef>,
        make: impl Fn(&str) -> Option<Vec<u8>>,
    ) {
        fn held(h: Option<&Held>) -> Option<&BundleRef> {
            h.map(|h| &h.bundle)
        }
        {
            let state = self.read();
            if held(state.current.as_ref()) == current && held(state.next.as_ref()) == next {
                return;
            }
        }
        let mut state = self.write();
        let kept = [state.current.take(), state.next.take()];
        let take = |wanted: Option<&BundleRef>| {
            let wanted = wanted?;
            let bytes = kept
                .iter()
                .flatten()
                .find(|h| h.bundle.hash == wanted.hash)
                .map(|h| Arc::clone(&h.bytes))
                .or_else(|| make(&wanted.hash).map(Arc::from))?;
            Some(Held {
                bundle: wanted.clone(),
                bytes,
            })
        };
        state.current = take(current);
        state.next = take(next);
    }

    /// The bytes of the bundle of `kind` with `hash`, if it is held.
    #[must_use]
    pub fn get(&self, kind: &str, hash: &str) -> Option<Arc<[u8]>> {
        let state = self.read();
        [&state.current, &state.next]
            .into_iter()
            .flatten()
            .find(|h| h.bundle.kind == kind && h.bundle.hash == hash)
            .map(|h| Arc::clone(&h.bytes))
    }

    /// The layout part of a handover: the held bundles with where to fetch them.
    ///
    /// The generation stays 0: a robot acts on the notices of every handover it
    /// takes, and the generation only orders later syncs against it.
    #[must_use]
    pub fn notices(&self) -> LayoutNotices {
        let state = self.read();
        let notice = |held: Option<&Held>| {
            held.map(|h| BundleNotice {
                kind: h.bundle.kind.clone(),
                map: h.bundle.map.clone(),
                hash: h.bundle.hash.clone(),
                size: h.bytes.len() as u64,
                url: state.base_url.as_ref().map_or_else(String::new, |base| {
                    format!("{base}{}", bundle_path(&h.bundle.kind, &h.bundle.hash))
                }),
            })
        };
        LayoutNotices {
            current: notice(state.current.as_ref()),
            next: notice(state.next.as_ref()),
            generation: 0,
        }
    }

    // A panic while the lock was held cannot leave the shelf half written: every
    // write replaces whole fields.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Shelf> {
        self.shelf.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Shelf> {
        self.shelf.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn layout(hash: &str) -> BundleRef {
        BundleRef {
            kind: probe_world::BUNDLE_KIND_LAYOUT.to_owned(),
            map: "m1".to_owned(),
            hash: hash.to_owned(),
        }
    }

    fn bytes_of(hash: &str) -> Vec<u8> {
        format!("bytes of {hash}").into_bytes()
    }

    #[test]
    fn holds_the_current_and_the_reserved_layout_and_nothing_else() {
        let shelf = BundleShelf::default();
        shelf.refresh(Some(&layout("a")), Some(&layout("b")), |h| {
            Some(bytes_of(h))
        });
        assert_eq!(
            shelf.get("layout", "a").as_deref(),
            Some(&b"bytes of a"[..])
        );
        assert_eq!(
            shelf.get("layout", "b").as_deref(),
            Some(&b"bytes of b"[..])
        );
        assert!(shelf.get("layout", "c").is_none());
        assert!(
            shelf.get("work-instructions", "a").is_none(),
            "another kind"
        );

        // The swap: the reserved one becomes current and the old one goes.
        shelf.refresh(Some(&layout("b")), None, |h| Some(bytes_of(h)));
        assert!(shelf.get("layout", "a").is_none());
        assert!(shelf.get("layout", "b").is_some());
    }

    #[test]
    fn makes_the_bytes_of_a_hash_once() {
        let shelf = BundleShelf::default();
        let calls = Cell::new(0);
        let counted = |hash: &str| {
            calls.set(calls.get() + 1);
            Some(bytes_of(hash))
        };
        shelf.refresh(Some(&layout("a")), None, counted);
        shelf.refresh(Some(&layout("a")), None, counted);
        shelf.refresh(Some(&layout("a")), Some(&layout("b")), counted);
        shelf.refresh(Some(&layout("b")), None, counted);
        assert_eq!(calls.get(), 2, "once for a, once for b");
    }

    #[test]
    fn notices_name_the_bytes_and_where_to_fetch_them() {
        let shelf = BundleShelf::default();
        shelf.refresh(Some(&layout("a")), None, |h| Some(bytes_of(h)));
        let unserved = shelf.notices().current.expect("current");
        assert_eq!(unserved.url, "", "no listener, no URL");
        assert_eq!(unserved.size, 10);

        shelf.set_base_url("https://fleet-a:8443/");
        let notices = shelf.notices();
        let current = notices.current.expect("current");
        assert_eq!(current.url, "https://fleet-a:8443/files/v1/layout/a");
        assert_eq!(
            (current.kind.as_str(), current.map.as_str()),
            ("layout", "m1")
        );
        assert_eq!(current.hash, "a");
        assert_eq!(notices.next, None);
    }

    #[test]
    fn a_bundle_that_cannot_be_made_is_not_noticed() {
        let shelf = BundleShelf::default();
        shelf.refresh(Some(&layout("a")), None, |_| None);
        assert_eq!(shelf.notices().current, None);
        assert!(shelf.get("layout", "a").is_none());
    }
}

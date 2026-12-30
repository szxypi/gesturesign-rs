//! Cache only the pure application rule lookup. Native window state is probed on every press.

use gs_core::{AppTargetKind, ApplicationManager, MatchUsing, WindowContext};
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(super) struct Exclusions {
    index: Arc<Index>,
    pub(super) need_title: bool,
    need_class: bool,
}

#[derive(Default)]
struct Index {
    executables: HashSet<String>,
    other: ApplicationManager,
}

struct Lookup {
    index: Weak<Index>,
    executable: String,
    title: String,
    class: String,
    ignored: bool,
}

impl Lookup {
    const EMPTY: Self = Self {
        index: Weak::new(),
        executable: String::new(),
        title: String::new(),
        class: String::new(),
        ignored: false,
    };
}

impl Exclusions {
    pub(super) fn new(apps: &ApplicationManager) -> Self {
        let mut index = Index::default();
        for rule in &apps.rules {
            if rule.kind != AppTargetKind::Ignored || !rule.is_enabled {
                continue;
            }
            if rule.match_using != MatchUsing::Executable || rule.is_regex {
                index.other.rules.push(rule.clone());
                continue;
            }
            // Plain names match exactly or with one extra .exe on either side.
            for name in rule.match_string.split([';', ',', '|']).map(str::trim) {
                if name.is_empty() {
                    continue;
                }
                let name = name.to_ascii_lowercase();
                if let Some(stem) = name.strip_suffix(".exe") {
                    index.executables.insert(stem.to_owned());
                }
                index.executables.insert(format!("{name}.exe"));
                index.executables.insert(name);
            }
        }
        Self {
            need_title: index.other.rules.iter().any(|rule| {
                matches!(
                    rule.match_using,
                    MatchUsing::WindowTitle | MatchUsing::TitleAndExecutable
                )
            }),
            need_class: index
                .other
                .rules
                .iter()
                .any(|r| r.match_using == MatchUsing::WindowClass),
            index: Arc::new(index),
        }
    }

    pub(super) fn is_ignored(&self, window: &WindowContext) -> bool {
        thread_local! {
            static RECENT: RefCell<[Lookup; 2]> = const { RefCell::new([Lookup::EMPTY; 2]) };
        }
        if self.index.executables.is_empty() && self.index.other.rules.is_empty() {
            return false;
        }
        RECENT.with_borrow_mut(|recent| {
            // Only enabled ignore rules participate. Fullscreen and native passthrough
            // are checked separately. A Weak keeps the policy address unique on reload.
            for hit in recent.iter() {
                if hit.index.as_ptr() == Arc::as_ptr(&self.index)
                    && hit.executable == window.executable
                    && (!self.need_title || hit.title == window.title)
                    && (!self.need_class || hit.class == window.class_name)
                {
                    return hit.ignored;
                }
            }
            recent.swap(0, 1);
            let entry = &mut recent[0];
            entry.index = Arc::downgrade(&self.index);
            entry.executable.clone_from(&window.executable);
            // Keep the original case in the cache key for regex rules.
            let names = &self.index.executables;
            let ignored = (!names.is_empty()
                && names.contains(&window.executable.to_ascii_lowercase()))
                || self.index.other.is_window_ignored(window);
            if self.need_title {
                entry.title.clone_from(&window.title);
            } else {
                entry.title.clear();
            }
            if self.need_class {
                entry.class.clone_from(&window.class_name);
            } else {
                entry.class.clear();
            }
            entry.ignored = ignored;
            ignored
        })
    }
}

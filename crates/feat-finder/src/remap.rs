//! Features that only give a plain key another meaning.

use crate::{
    behavior::{KeyFilter, On, Part, Rule, give_back},
    ctx::{COMMAND, Ctx, tap},
    view::{self, Focus},
};
use anyhow::Result;
use nitfix_core::{FeatureId, FilterSlot, Host, Key, Mods, Signal};
use std::sync::Arc;

pub const RETURN: Key = Key(36);
const ENTER: Key = Key(76);
const F2: Key = Key(120);
pub const DELETE: Key = Key(51);
const FORWARD_DELETE: Key = Key(117);
const ESCAPE: Key = Key(53);
const UP: Key = Key(126);

pub const PLAIN: Mods = Mods { command: false, shift: false, option: false, control: false, function: false };
pub const SHIFT: Mods = Mods { shift: true, ..PLAIN };

const FILES: &[Focus] = &[Focus::Files];
const FILES_AND_DESKTOP: &[Focus] = &[Focus::Files, Focus::Desktop];

pub enum Remap {
    OpenWithReturn,
    DeleteToTrash,
    EscapeToParent,
}

impl Remap {
    fn rules(&self) -> Vec<Rule> {
        let rule = |key, mods, name, places| Rule { on: On::Key(key), mods, name, places };
        match self {
            Self::OpenWithReturn => vec![
                rule(RETURN, PLAIN, "open", FILES_AND_DESKTOP),
                rule(ENTER, PLAIN, "open", FILES_AND_DESKTOP),
                rule(RETURN, SHIFT, "rename", FILES_AND_DESKTOP),
                rule(ENTER, SHIFT, "rename", FILES_AND_DESKTOP),
                rule(F2, PLAIN, "rename", FILES_AND_DESKTOP),
            ],
            Self::DeleteToTrash => {
                vec![
                    rule(DELETE, PLAIN, "trash", FILES_AND_DESKTOP),
                    rule(FORWARD_DELETE, PLAIN, "trash", FILES_AND_DESKTOP),
                ]
            }
            Self::EscapeToParent => vec![rule(ESCAPE, PLAIN, "parent", FILES)],
        }
    }
}

fn places(name: &str) -> &'static [Focus] {
    if name == "parent" { FILES } else { FILES_AND_DESKTOP }
}

impl Part for Remap {
    fn id(&self) -> FeatureId {
        match self {
            Self::OpenWithReturn => FeatureId::OpenWithReturn,
            Self::DeleteToTrash => FeatureId::DeleteKeyTrash,
            Self::EscapeToParent => FeatureId::EscapeToParent,
        }
    }

    fn start(&mut self, ctx: &Arc<Ctx>, host: &dyn Host) -> Result<()> {
        if let Self::DeleteToTrash = self {
            ctx.claim_delete(self.id())?;
        }
        host.add_filter(
            self.id(),
            FilterSlot::Normal,
            Box::new(KeyFilter::new(ctx, self.rules(), host.poster(self.id()))),
        );
        Ok(())
    }

    fn stop(&mut self, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        ctx.free_delete(self.id());
        Ok(())
    }

    fn signal(&mut self, signal: &Signal, ctx: &Arc<Ctx>, _host: &dyn Host) -> Result<()> {
        let Signal::Custom { name, data } = signal else { return Ok(()) };
        if !ctx.live(places(name)) {
            return give_back(data);
        }
        match *name {
            "open" => ctx.press('o', COMMAND),
            "rename" => tap(RETURN, PLAIN),
            "trash" => tap(DELETE, COMMAND),
            // Escape still ends a search and closes Quick Look.
            "parent" if view::searching() || view::quick_look_open() => give_back(data)?,
            "parent" => tap(UP, COMMAND),
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        behavior::tests::{down, recorder},
        ctx::{FINDER, lock},
    };
    use nitfix_core::{InputFilter, Verdict};

    fn press(remap: &Remap, focus: Focus, key: Key, mods: Mods) -> Option<&'static str> {
        let ctx = Arc::new(Ctx::default());
        lock(&ctx.cache).focus = focus;
        let (post, seen) = recorder();
        let verdict = KeyFilter::new(&ctx, remap.rules(), post).on_input(&down(key.0, mods, false), Some(FINDER));
        let name = lock(&seen).first().copied();
        assert_eq!(verdict == Verdict::Consume, name.is_some());
        name
    }

    #[test]
    fn return_opens_and_shift_return_or_f2_renames() {
        let remap = Remap::OpenWithReturn;
        assert_eq!(press(&remap, Focus::Files, RETURN, PLAIN), Some("open"));
        assert_eq!(press(&remap, Focus::Desktop, ENTER, PLAIN), Some("open"));
        assert_eq!(press(&remap, Focus::Files, RETURN, SHIFT), Some("rename"));
        assert_eq!(press(&remap, Focus::Files, F2, PLAIN), Some("rename"));
        assert_eq!(press(&remap, Focus::Text, RETURN, PLAIN), None);
        assert_eq!(press(&remap, Focus::Other, RETURN, PLAIN), None);
        assert_eq!(press(&remap, Focus::Files, RETURN, COMMAND), None);
    }

    #[test]
    fn delete_and_escape_keep_their_job_elsewhere() {
        assert_eq!(press(&Remap::DeleteToTrash, Focus::Desktop, DELETE, PLAIN), Some("trash"));
        assert_eq!(press(&Remap::DeleteToTrash, Focus::Files, FORWARD_DELETE, PLAIN), Some("trash"));
        assert_eq!(press(&Remap::DeleteToTrash, Focus::Text, DELETE, PLAIN), None);
        assert_eq!(press(&Remap::DeleteToTrash, Focus::Sidebar, DELETE, PLAIN), None);
        assert_eq!(press(&Remap::DeleteToTrash, Focus::Files, DELETE, COMMAND), None);
        assert_eq!(press(&Remap::EscapeToParent, Focus::Files, ESCAPE, PLAIN), Some("parent"));
        assert_eq!(press(&Remap::EscapeToParent, Focus::QuickLook, ESCAPE, PLAIN), None);
        assert_eq!(press(&Remap::EscapeToParent, Focus::Desktop, ESCAPE, PLAIN), None);
    }
}

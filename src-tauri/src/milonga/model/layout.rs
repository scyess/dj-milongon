//! The tandas' layout: where tandas go, and the cortina slots between them
//! (tanda, slot, tanda, ... tanda). More of [`Milonga`]'s methods, in their
//! own file (in Java, one class's methods can't be split like this; in Rust a
//! type can have several `impl` blocks). As a child module of `model`, it
//! sees `Milonga`'s private fields. Tested with the rest, in `model`'s tests.

use super::{CortinaSlot, EditError, Item, Milonga, Tanda};

impl Milonga {
    /// Puts `tanda` at place `index` (0: first; the number of tandas: last),
    /// with a new empty cortina slot after it, so the slot before it keeps
    /// its cortina where it is (owner's rule, 2026-12-16: a new tanda goes
    /// just above an existing one). Last, the new slot goes before it
    /// instead; in an empty milonga there is none.
    pub fn insert_tanda(&mut self, index: usize, tanda: Tanda) -> Result<(), EditError> {
        let count = self.tandas().count();
        if index > count {
            return Err(EditError::NoSuchTanda(index));
        }
        let (mut tandas, mut cortinas) = self.split();
        tandas.insert(index, tanda);
        if count > 0 {
            cortinas.insert(index.min(cortinas.len()), CortinaSlot::default());
        }
        self.join(tandas, cortinas);
        Ok(())
    }

    /// Moves a tanda to position `to` among the tandas. Cortina slots belong
    /// to the gaps, so they stay where they are (the owner's choice).
    pub fn move_tanda(&mut self, from: usize, to: usize) -> Result<(), EditError> {
        self.tanda(from)?;
        let (mut tandas, cortinas) = self.split();
        let tanda = tandas.remove(from);
        tandas.insert(to.min(tandas.len()), tanda);
        self.join(tandas, cortinas);
        Ok(())
    }

    /// Whether removing tanda `index` would lose a cortina (`remove_tanda`:
    /// the slots on either side become one, keeping a cortina if either had
    /// one, the earlier if both did). It does if both slots have one (the
    /// later goes), for the first tanda if the slot after it has one, and
    /// for the last if the slot before it has one. For the question asked
    /// before removing (owner's rule, 2026-12-16: warn only then).
    pub fn removal_loses_cortina(&self, index: usize) -> bool {
        let slots = self.cortinas().count();
        let filled = |slot: usize| self.cortinas().nth(slot).is_some_and(|s| s.path.is_some());
        if slots == 0 || index > slots {
            false
        } else if index == 0 {
            filled(0)
        } else if index == slots {
            filled(index - 1)
        } else {
            filled(index - 1) && filled(index)
        }
    }

    /// Removes a tanda. The gaps before and after it become one slot, which
    /// keeps a cortina if either had one (the earlier one if both did). The
    /// slot that stays is the one whose cortina stays (the earlier one if
    /// neither had one), id and all: what plays or is selected there follows.
    pub fn remove_tanda(&mut self, index: usize) -> Result<Tanda, EditError> {
        self.tanda(index)?;
        let (mut tandas, mut cortinas) = self.split();
        let removed = tandas.remove(index);
        if !cortinas.is_empty() {
            if index == 0 {
                cortinas.remove(0);
            } else if index == cortinas.len() {
                cortinas.remove(index - 1);
            } else {
                let after = cortinas.remove(index);
                if cortinas[index - 1].path.is_none() && after.path.is_some() {
                    cortinas[index - 1] = after;
                }
            }
        }
        self.join(tandas, cortinas);
        Ok(removed)
    }

    /// Takes the items apart into tandas and the slots between them. Only
    /// valid for the classic layout, which every mutator keeps.
    fn split(&mut self) -> (Vec<Tanda>, Vec<CortinaSlot>) {
        let mut tandas = Vec::new();
        let mut cortinas = Vec::new();
        for item in std::mem::take(&mut self.items) {
            match item {
                Item::Tanda(tanda) => tandas.push(tanda),
                Item::Cortina(slot) => cortinas.push(slot),
            }
        }
        (tandas, cortinas)
    }

    /// The inverse of [`Milonga::split`]: tanda, slot, tanda, slot, ... tanda.
    fn join(&mut self, tandas: Vec<Tanda>, cortinas: Vec<CortinaSlot>) {
        debug_assert_eq!(cortinas.len(), tandas.len().saturating_sub(1));
        let mut cortinas = cortinas.into_iter();
        for (i, tanda) in tandas.into_iter().enumerate() {
            if i > 0 {
                self.items
                    .push(Item::Cortina(cortinas.next().unwrap_or_default()));
            }
            self.items.push(Item::Tanda(tanda));
        }
    }

    /// Whether "Clear empty tandas" would remove any: an empty tanda whose
    /// removal loses no cortina.
    pub fn has_clearable_tanda(&self) -> bool {
        self.clearable_tanda().is_some()
    }

    /// "Clear empty tandas" (the owner's rule, 2026-12-17): removes every
    /// empty tanda except one with a filled cortina slot on each side (the
    /// first and last tandas have one side), as removing it would lose one.
    /// Each goes as the tanda's × would remove it; its neighbours are checked
    /// again after. How many went.
    pub fn clear_empty_tandas(&mut self) -> usize {
        let mut removed = 0;
        while let Some(index) = self.clearable_tanda() {
            if self.remove_tanda(index).is_err() {
                break;
            }
            removed += 1;
        }
        removed
    }

    /// The first empty tanda "Clear empty tandas" would remove.
    fn clearable_tanda(&self) -> Option<usize> {
        self.tandas()
            .enumerate()
            .find(|(index, tanda)| tanda.tracks.is_empty() && !self.removal_loses_cortina(*index))
            .map(|(index, _)| index)
    }
}

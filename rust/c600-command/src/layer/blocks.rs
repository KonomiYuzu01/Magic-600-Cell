//! The solver's two blocks: places that the solver lists, each with the piece that belongs there. `block/home` has the piece
//! whose home the place is, `block/current` the one that stood there when the place was listed ([`super::kept::Block`]). A
//! layer of locks may hold a block ([`super::lock_rows`]).
//!
//! Only the solver's own press changes a block, and each press is one step of the desk. `mode` says when a member stands
//! right: `position` when the piece is there, `exact` when it is also turned right, that is as at home, or as it was turned
//! when it was listed. When the last member of a block comes to stand right by a turn, the solve has a moment
//! ([`super::completion::MomentKind::BlockJoined`]).
//!
//! A block can be carried along by a word of the solver ([`super::block_reference`]), and then the places of `block/home` are no
//! more the homes of their pieces.
//!
//! Nothing here chooses a piece or a place, and nothing says how a member gets to its place.

use std::collections::BTreeMap;

use c600_jumble::levels;
use c600_kernel::PIECES;

use super::kept::{Block, BlockMember, BlockMode, Kept};
use super::locks::{nobody, ADD_CURRENT, ADD_HOME, BLOCK_PREFIX, MEMBERS, TAKE_OUT};
use super::preview::engine;
use super::*;

/// The names of the two blocks, as their records have them behind the prefix.
pub(super) const BLOCKS: [&str; 2] = ["current", "home"];
const CURRENT: &str = BLOCKS[0];
const HOME: &str = BLOCKS[1];

/// Where a word takes the stickers: from the slots `from`, ascending, to the slots `to`.
pub(super) struct Carried<'a> {
    pub(super) from: &'a [i32],
    pub(super) to: &'a [i32],
}

impl Carried<'_> {
    fn slot(&self, slot: u64) -> u64 {
        self.from.binary_search(&(slot as i32)).map_or(slot, |at| self.to[at] as u64)
    }
}

/// What a `BlockRequirementRef` names: a place, and the block when both have it.
struct Requirement<'a> {
    place: u64,
    block: Option<&'a str>,
}

/// A block as it stands at the head.
#[derive(Clone, Default)]
pub(super) struct Stood {
    block: Block,
    /// The digest of the record's payload: a block with other members is another block.
    pub(super) members: String,
    /// Whether there is a member and every one stands right.
    pub(super) right: bool,
}

pub(super) fn record_of(block: &str) -> String {
    format!("{BLOCK_PREFIX}{block}")
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

/// A `PositionId`: a place of the model, 0 to 177,119.
pub(crate) fn position(value: &Value) -> Option<u64> {
    value.as_i64().and_then(|place| u64::try_from(place).ok()).filter(|&place| place < PIECES as u64)
}

/// `PositionIds`: a list of at least one place.
pub(crate) fn positions(value: &Value) -> Option<Vec<u64>> {
    let places: Vec<u64> = value.as_array()?.iter().map(position).collect::<Option<_>>()?;
    (!places.is_empty()).then_some(places)
}

/// Whether `value` is a `BlockRequirementRef`, `{"position": PositionId, "block"?: "current" | "home"}`.
pub(crate) fn requirement_ref(value: &Value) -> bool {
    requirement(value).is_some()
}

fn requirement(value: &Value) -> Option<Requirement<'_>> {
    let fields = value.as_object()?;
    let block = match fields.get("block") {
        Some(block) => Some(block.as_str().filter(|block| BLOCKS.contains(block))?),
        None => None,
    };
    let place = position(fields.get("position")?)?;
    (fields.len() == 1 + usize::from(block.is_some())).then_some(Requirement { place, block })
}

pub(super) fn write_of(row: &str, block: &str, members: BTreeMap<u64, BlockMember>) -> RecordWrite {
    let payload = Block { members: members.into_values().collect() }.to_payload();
    RecordWrite { name: record_of(block), value: Some(RecordValue { payload, provenance: row.to_owned() }) }
}

/// What the completion of a press names as its result: the digest of the block.
fn result(write: &RecordWrite) -> String {
    write.value.as_ref().map_or_else(String::new, |value| digest(&value.payload))
}

impl<S: Store> CommandLayer<S> {
    /// The members of a block by their places. A record of such a name that is no block is one from before the blocks, and
    /// counts as an empty one.
    pub(super) fn members_of(&self, block: &str) -> BTreeMap<u64, BlockMember> {
        let name = record_of(block);
        let block = self.record(&name).and_then(|value| Block::read(&name, &value.payload).ok()).unwrap_or_default();
        block.members.into_iter().map(|member| (member.place, member)).collect()
    }

    /// Whether a row of this file can be pressed now.
    pub(super) fn block_gate(&self, row: &str) -> Result<(), Error> {
        match row == TAKE_OUT && BLOCKS.iter().all(|block| self.members_of(block).is_empty()) {
            true => Err(invalid("No block has a member yet.")),
            false => Ok(()),
        }
    }

    /// Lists places in a block or takes one out: one step of the desk.
    pub(super) fn write_block(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?.clone();
        forms::check(&row, argument_names(&row, &invocation.args)?, &self.revision)?;
        let write = self.block_change(&row.id, &invocation.args)?;
        let writes = self.checked_writes(&row.id, &result(&write), Cow::Owned(vec![write]))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(Meta::of(caller, invocation, request), job, writes, None);
        self.transact(adoption)
    }

    /// What the row `row` with `args`, which have their forms, makes of a block.
    pub(super) fn block_change(&self, row: &str, args: &Value) -> Result<RecordWrite, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, format!("`{row}` was given another form"));
        if row == TAKE_OUT {
            let Requirement { place, block } = args.get("requirement").and_then(requirement).ok_or_else(form)?;
            let has = |of: &&str| block.is_none_or(|block| block == *of) && self.members_of(of).contains_key(&place);
            let having: Vec<&str> = BLOCKS.into_iter().filter(has).collect();
            let [block] = having[..] else {
                return Err(invalid(match (block, having.len()) {
                    (Some(block), _) => format!("The block {block} does not have the place {place}."),
                    (None, 0) => format!("No block has the place {place}."),
                    (None, _) => format!("Both blocks have the place {place}. Say of which one it goes."),
                }));
            };
            let mut members = self.members_of(block);
            members.remove(&place);
            return Ok(write_of(row, block, members));
        }
        let places = args.get("positions").and_then(positions).ok_or_else(form)?;
        let mode = args.get("mode").and_then(Value::as_str).and_then(BlockMode::from_name).ok_or_else(form)?;
        let block = if row == ADD_HOME { HOME } else { CURRENT };
        let mut members = self.members_of(block);
        let new: BTreeSet<u64> = places.into_iter().collect();
        if new.iter().filter(|place| !members.contains_key(place)).count() + members.len() > MEMBERS {
            return Err(invalid(format!("A block has at most {MEMBERS} places.")));
        }
        if block == HOME {
            self.at_their_homes(&members, &new)?;
        }
        let new: Vec<BlockMember> = match block {
            HOME => new.into_iter().map(|place| BlockMember { place, piece: place, mode, slots: None }).collect(),
            _ => self.as_they_stand(new, mode)?,
        };
        members.extend(new.into_iter().map(|member| (member.place, member)));
        Ok(write_of(row, block, members))
    }

    /// Refuses `places` for the home block where a member that a word carried along stands in the way: it has one of them, or
    /// its piece is at home at one of them. The one would go without a word, and the other would list a piece twice. A word can
    /// also turn a piece in its place: a home says so by its slots.
    fn at_their_homes(&self, members: &BTreeMap<u64, BlockMember>, places: &BTreeSet<u64>) -> Result<(), Error> {
        let carried = |member: &&BlockMember| {
            (member.place != member.piece || member.slots.is_some())
                && (places.contains(&member.place) || places.contains(&member.piece))
        };
        let Some(member) = members.values().find(carried) else { return Ok(()) };
        let (piece, place) = (self.place_words(member.piece as i64), self.place_words(member.place as i64));
        if member.place == member.piece {
            return Err(invalid(format!(
                "The block home has the piece of {piece} in its place as a word turned it. Take that one out first."
            )));
        }
        Err(invalid(format!(
            "The block home has the piece of {piece} at {place}, where a word carried it. Take that one out first."
        )))
    }

    /// The pieces that stand on `places` now, each as it is turned when `mode` asks for that.
    fn as_they_stand(&self, places: BTreeSet<u64>, mode: BlockMode) -> Result<Vec<BlockMember>, Error> {
        let none = |place: u64| invalid(format!("The place {place} cannot be listed: {}.", nobody(place as u32)));
        let numbers: Vec<u32> = places.iter().map(|&place| place as u32).collect();
        let on = places.into_iter().zip(self.on_places(&numbers)?);
        let on = on.map(|(place, piece)| Ok((place, piece.ok_or_else(|| none(place))?)));
        let on: Vec<(u64, u32)> = on.collect::<Result<_, Error>>()?;
        let turned: Vec<Option<Vec<u64>>> = match (mode, &self.jumbled) {
            (BlockMode::Position, _) => vec![None; on.len()],
            (BlockMode::Exact, None) => {
                let pieces: Vec<i64> = on.iter().map(|&(_, piece)| piece.into()).collect();
                let rows = self.kernel.positions(&self.current, &pieces)?;
                rows.iter().map(|row| Some(row.slots.iter().map(|&slot| slot as u64).collect())).collect()
            }
            (BlockMode::Exact, Some(jumbled)) => {
                let turned = |&(place, piece)| self.posed_slots(jumbled, piece)?.ok_or_else(|| none(place)).map(Some);
                on.iter().map(turned).collect::<Result<_, Error>>()?
            }
        };
        let member = |((place, piece), slots): ((u64, u32), _)| BlockMember { place, piece: piece.into(), mode, slots };
        Ok(on.into_iter().zip(turned).map(member).collect())
    }

    /// Where the stickers of `piece` stand with Jumble on, in the order of its home slots; `None` off the grid.
    fn posed_slots(&self, jumbled: &Jumbled, piece: u32) -> Result<Option<Vec<u64>>, Error> {
        let context = &self.twists.as_ref().expect("Jumble is on under a menu").context;
        let Some(turn) = jumbled.derived.state().pose_of(piece as usize).kidx() else { return Ok(None) };
        let slots = levels::tables(context).and_then(|tables| tables.piece_slots(context, piece as usize, turn));
        Ok(Some(slots.map_err(engine)?.into_iter().map(u64::from).collect()))
    }

    /// Whether `member` stands right at the head.
    pub(super) fn stands_right(&self, member: &BlockMember) -> bool {
        let (place, piece) = (member.place as usize, member.piece as usize);
        let home = |of| self.kernel.home_slots(of).expect("a place of the model").iter().map(|&slot| slot as u64);
        let wanted = || member.slots.clone().unwrap_or_else(|| home(piece).collect());
        match (&self.jumbled, member.mode) {
            (None, BlockMode::Position) => {
                let (labels, of) = (self.current.labels(), self.kernel.slot_positions());
                home(place).all(|slot| of[labels[slot as usize] as usize] as usize == piece)
            }
            (None, BlockMode::Exact) => {
                let labels = self.current.labels();
                home(piece).zip(wanted()).all(|(sticker, slot)| labels[slot as usize] as u64 == sticker)
            }
            (Some(jumbled), BlockMode::Position) => {
                let context = &self.twists.as_ref().expect("Jumble is on under a menu").context;
                // A fixed centre never leaves its place.
                let fixed = context.model.orbit_id[piece] < 0 && piece == place;
                let turn = jumbled.derived.state().pose_of(piece).kidx();
                let there = turn.zip(levels::tables(context).ok());
                fixed || there.is_some_and(|(turn, tables)| tables.image(context, piece, turn) as usize == place)
            }
            (Some(jumbled), BlockMode::Exact) => {
                self.posed_slots(jumbled, member.piece as u32).is_ok_and(|slots| slots == Some(wanted()))
            }
        }
    }

    /// The members of `block` where the word of `carried` takes them ([`super::block_reference`]), each with its piece and its mode.
    pub(super) fn carry(
        &self,
        block: &str,
        members: &BTreeMap<u64, BlockMember>,
        carried: &Carried,
    ) -> BTreeMap<u64, BlockMember> {
        let positions = self.kernel.slot_positions();
        let home = |of: u64| self.kernel.home_slots(of as usize).expect("a place of the model");
        let carry = |member: &BlockMember| {
            let place = positions[carried.slot(home(member.place)[0] as u64) as usize] as u64;
            let slots = (member.mode == BlockMode::Exact).then(|| {
                let wanted = || home(member.piece).iter().map(|&slot| slot as u64).collect();
                let wanted: Vec<u64> = member.slots.clone().unwrap_or_else(wanted);
                wanted.into_iter().map(|slot| carried.slot(slot)).collect::<Vec<_>>()
            });
            // A member of the home block that is turned as at home says so without its slots, as the row that lists it does.
            let at_home =
                |slots: &Vec<u64>| slots.iter().copied().eq(home(member.piece).iter().map(|&slot| slot as u64));
            let slots = slots.filter(|slots| block != HOME || !at_home(slots));
            (place, BlockMember { place, slots, ..member.clone() })
        };
        members.values().map(carry).collect()
    }

    /// Whether `block` is one that the model can have: ascending places, pieces of their orbits, and the slots of a piece
    /// on its place.
    fn formed(&self, block: &Block) -> bool {
        let (orbits, positions) = (self.kernel.position_orbits(), self.kernel.slot_positions());
        let member = |member: &BlockMember| {
            let [place, piece] = [member.place, member.piece].map(|of| usize::try_from(of).unwrap_or(PIECES));
            let Some(home) = self.kernel.home_slots(piece).filter(|_| place < PIECES) else { return false };
            let on_place = |slot: &u64| positions.get(*slot as usize).is_some_and(|&of| of as usize == place);
            let turned = member.slots.as_ref();
            orbits[place] == orbits[piece]
                && turned.is_none_or(|slots| slots.len() == home.len() && slots.iter().all(on_place))
        };
        block.members.len() <= MEMBERS
            && block.members.is_sorted_by(|a, b| a.place < b.place)
            && block.members.iter().all(member)
    }

    /// Whether a stored action under one of the three rows is one that the solver's press made there. Which pieces stood
    /// where is not asked again: a reader of a journal may not keep the puzzle.
    pub(super) fn replay_block(&self, stored: &Transaction) -> Result<(), String> {
        if ![ADD_CURRENT, ADD_HOME, TAKE_OUT].contains(&&*stored.row) {
            return Ok(());
        }
        let by_hand = stored.kind == TransactionKind::Workspace
            && matches!(stored.caller, Caller::Shell)
            && stored.budget.is_none()
            && !stored.confirm;
        let made = match &*stored.records {
            [write] if by_hand && stored.result.as_deref() == Some(&*result(write)) => self.block_made(stored, write),
            _ => None,
        };
        made.ok_or_else(|| format!("a block by `{}` that no press of the solver makes", stored.row))
    }

    fn block_made(&self, stored: &Transaction, write: &RecordWrite) -> Option<()> {
        let after = Block::read(&write.name, &write.value.as_ref()?.payload).ok().filter(|block| self.formed(block))?;
        let name = write.name.strip_prefix(BLOCK_PREFIX)?;
        let name = BLOCKS.into_iter().find(|block| *block == name)?;
        let before = self.members_of(name);
        let new: Vec<&BlockMember> =
            after.members.iter().filter(|member| before.get(&member.place) != Some(member)).collect();
        let left = before.keys().filter(|place| !after.members.iter().any(|member| member.place == **place)).count();
        let one_mode = new.windows(2).all(|pair| pair[0].mode == pair[1].mode);
        let fits = match &*stored.row {
            TAKE_OUT => new.is_empty() && left == 1,
            ADD_HOME => {
                let places = new.iter().map(|member| member.place).collect();
                name == HOME
                    && new.iter().all(|member| member.piece == member.place && member.slots.is_none())
                    && self.at_their_homes(&before, &places).is_ok()
            }
            _ => {
                let asked = |member: &&BlockMember| member.slots.is_some() == (member.mode == BlockMode::Exact);
                name == CURRENT && new.iter().all(asked)
            }
        };
        let fits = fits && one_mode && (stored.row == TAKE_OUT || left == 0);
        let members = after.members.iter().map(|member| (member.place, member.clone())).collect();
        (fits && write_of(&stored.row, name, members) == *write).then_some(())
    }

    /// Step 10 for the blocks: the new head and the records stand already, and `moved` says that the puzzle is another than
    /// before. Gives the blocks whose last member came to stand right with that, each with the digest of its members.
    pub(super) fn follow_blocks(&mut self, t: &Transaction, moved: bool) -> Vec<(&'static str, String)> {
        let mut joined = Vec::new();
        for (at, name) in BLOCKS.into_iter().enumerate() {
            let record = record_of(name);
            let written = t.record.iter().chain(&t.records).any(|write| write.name == record);
            if written {
                let payload = self.record(&record).map(|value| &value.payload);
                let block = payload.and_then(|payload| Some((Block::read(&record, payload).ok()?, digest(payload))));
                let (block, members) = block.filter(|(block, _)| self.formed(block)).unwrap_or_default();
                self.completion.blocks[at] = Stood { block, members, right: false };
            }
            if !written && !moved {
                continue;
            }
            let Stood { block, members, right: before } = &self.completion.blocks[at];
            let right = !block.members.is_empty() && block.members.iter().all(|member| self.stands_right(member));
            if right && !before && !written {
                joined.push((name, members.clone()));
            }
            self.completion.blocks[at].right = right;
        }
        joined
    }
}

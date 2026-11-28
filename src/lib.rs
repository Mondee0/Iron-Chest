//! Iron Chest: larger storage chests made of iron, gold and diamond, plus a Crystal Chest
//! that shows up to twenty of its items floating above it.
//! A mod for Weft; depends on the base game for materials and the functional tab.

use weft_sdk::*;

use std::collections::HashMap;
use std::sync::Mutex;

use base_api::recipes::CRAFTING;
use base_api::tabs::FUNCTIONAL;

declare_mod!(deps: ["base"], init: init);

static IRON_CHEST: Block = Block::named("iron_chest");
static GOLD_CHEST: Block = Block::named("gold_chest");
static DIAMOND_CHEST: Block = Block::named("diamond_chest");
static CRYSTAL_CHEST: Block = Block::named("crystal_chest");

static IRON_CHEST_MENU: Menu = Menu::named("iron_chest");
static GOLD_CHEST_MENU: Menu = Menu::named("gold_chest");
static DIAMOND_CHEST_MENU: Menu = Menu::named("diamond_chest");
static CRYSTAL_CHEST_MENU: Menu = Menu::named("crystal_chest");

/// Item entities currently floating above a crystal chest, one per displayed slot.
static DISPLAY: Component<[u64; 20]> = Component::named("display");
/// Marks the display item entities so pickup can be refused for them.
static IS_DISPLAY: Component<bool> = Component::named("is_display");
/// Marks the stack itself so a picked-up display item can be deleted from the player.
static DISPLAY_STACK: Component<bool> = Component::named("display_stack");
/// Display entities by chest position, so they can be removed when the block is broken even after
/// its block entity is gone.
static DISPLAY_BY_POS: std::sync::LazyLock<Mutex<HashMap<BlockPos, [u64; 20]>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn init(r: &mut Registry) {
    r.instance_component(&DISPLAY, [0; 20], component_flags::SAVE);
    r.instance_component(&IS_DISPLAY, false, component_flags::SAVE);
    r.stack_component(&DISPLAY_STACK, 0);
    r.edit(&ITEM).attach(&IS_DISPLAY);
    r.before_event(&actions::PICKUP_ITEM, |a| {
        let w = a.world();
        let item = a.query().other;
        if w.component(Holder::entity(item), &IS_DISPLAY).unwrap_or(false) {
            Verdict::Deny
        } else {
            Verdict::Abstain
        }
    });
    // Last line of defence: if a display stack still reaches a player, delete it at once.
    r.on_event(&actions::PICKUP_ITEM, |b| {
        let w = b.world();
        for v in b.iter() {
            if !DISPLAY_STACK.on_stack_own(&v.stack).unwrap_or(false) {
                continue;
            }
            let inv = w.inventory(v.entity);
            for i in 0..inv.len() {
                let s = inv.get(i);
                if s.stacks_with(&v.stack) && DISPLAY_STACK.on_stack_own(&s).unwrap_or(false) {
                    inv.set(i, ItemStack::EMPTY);
                    break;
                }
            }
        }
    });
    r.system(&DISPLAY, sync_display);

    chest(r, &IRON_CHEST, &IRON_CHEST_MENU, 3.5, 54, 6, "iron_chest_top", "iron_chest_side", "iron_chest_front");
    chest(r, &GOLD_CHEST, &GOLD_CHEST_MENU, 4.0, 81, 9, "gold_chest_top", "gold_chest_side", "gold_chest_front");
    chest(r, &DIAMOND_CHEST, &DIAMOND_CHEST_MENU, 5.0, 108, 12, "Diamond_chest_top", "Diamond_chest_side", "Diamond_chest_front");
    chest(
        r,
        &CRYSTAL_CHEST,
        &CRYSTAL_CHEST_MENU,
        6.0,
        108,
        12,
        "Crystal_chest_top",
        "Crystal_chest_side",
        "Crystal_chest_front",
    );

    let kind = &CRAFTING;
    r.shaped(kind, "iron_chest", 1, &["###", "#c#", "###"], &[('#', "#ingots/iron"), ('c', "base:chest")]);
    r.shaped(kind, "gold_chest", 1, &["###", "#c#", "###"], &[('#', "#ingots/gold"), ('c', "iron_chest")]);
    r.shaped(kind, "diamond_chest", 1, &["###", "#c#", "###"], &[('#', "#gems/diamond"), ('c', "gold_chest")]);
    r.shaped(kind, "crystal_chest", 1, &["###", "#c#", "###"], &[('#', "#glass"), ('c', "diamond_chest")]);
}

/// Register one chest block, its menu and its inventory.
fn chest(
    r: &mut Registry,
    block: &'static Block,
    menu: &'static Menu,
    hardness: f32,
    slots: u32,
    rows: u32,
    top: &'static str,
    side: &'static str,
    front: &'static str,
) {
    let mut b = r
        .block(block)
        .sound_group("base:block.wood")
        .facing(Facings::HORIZONTAL, Toward::Player)
        .states(move |_, s| {
            s.texture(side)
                .ends(top)
                .front(front)
                .model_box([1.0, 0.0, 1.0], [15.0, 14.0, 15.0])
        })
        .hardness(hardness)
        .mined_by("pickaxe", tool_tier::IRON)
        .tab(&FUNCTIONAL);
    if block.name() == CRYSTAL_CHEST.name() {
        // An open frame so the display items inside are visible.
        b = b
            .states(move |_, s| {
                s.texture(side)
                    .ends(top)
                    .front(front)
                    .model_box([1.0, 0.0, 1.0], [15.0, 14.0, 15.0])
                    .cutout()
            })
            .attach(&DISPLAY)
            .inventory(slots)
            .on_break(clear_display);
    } else {
        b = b.inventory(slots);
    }
    b.opens(menu);
    r.menu(menu)
        .group("chest", Slots::chest(rows).holder())
        .default_screen();
}

/// Remove the display items when their crystal chest is broken.
fn clear_display(w: &World, c: &BlockChange) {
    let ids = DISPLAY_BY_POS.lock().unwrap().remove(&c.pos);
    for ent in ids.unwrap_or([0; 20]) {
        if ent != 0 {
            w.despawn(ent);
        }
    }
}

const TPS: f32 = 20.0;
const ITEM_Y: f64 = 0.35;

/// Keep one floating item entity per filled display slot (the first twenty slots) of a crystal
/// chest. Weft's item entities spin where they float, so the items look like a display.
fn sync_display(b: &mut SystemBatch<[u64; 20]>) {
    let w = b.world();
    for (owner, shown, _) in b.iter_mut() {
        // A system's holder has pos (0,0,0); ask the engine where the block really is.
        let Some(p) = w.block_location(owner.entity) else { continue };
        let inv = w.inventory(owner);
        let n = 20_u32.min(inv.len());
        let mut keep = [0_u64; 20];
        for slot in 0..n {
            let stack = inv.get(slot);
            if stack.is_empty() {
                continue;
            }
            let col = (slot % 4) as f64;
            let row = (slot / 4) as f64;
            let x = p.x as f64 + 0.5 + (col - 1.5) * 0.08;
            let z = p.z as f64 + 0.5 + (row - 2.0) * 0.08;
            let old = shown[slot as usize];
            let state = if old != 0 { w.entity(old) } else { None };
            keep[slot as usize] = match state {
                Some(st) => {
                    // Client bob = sin(age_seconds * 2.5) * 0.06 + 0.15, using the item's own age.
                    let bob = ((st.age as f32 / TPS) * 2.5).sin() * 0.06 + 0.15;
                    w.entity_modify(old).pos(Vec3 { x, y: p.y as f64 + ITEM_Y - bob as f64, z });
                    // Cancel the engine's gravity that piles up between ticks.
                    w.entity_modify(old).velocity(Vec3 { x: 0.0, y: 0.0, z: 0.0 });
                    old
                }
                None => {
                    let at = Vec3 { x, y: p.y as f64 + ITEM_Y - 0.15, z }; // bob at age 0 is 0.15
                    let ent = w.spawn_with(
                        &ITEM,
                        at,
                        &Spawn::new()
                            .stack(stack.with(&DISPLAY_STACK, true))
                            .pickup_delay(u32::MAX)
                            .velocity(Vec3 { x: 0.0, y: 0.0, z: 0.0 }),
                    );
                    if ent == 0 {
                        weft_sdk::warn!("crystal display: spawn failed at {:?} for slot {}", at, slot);
                    } else {
                        w.set_component(Holder::entity(ent), &IS_DISPLAY, true);
                    }
                    ent
                }
            };
        }
        for i in 0..20 {
            if shown[i] != 0 && !keep.contains(&shown[i]) {
                w.despawn(shown[i]);
            }
        }
        *shown = keep;
        DISPLAY_BY_POS.lock().unwrap().insert(p, keep);
    }
}

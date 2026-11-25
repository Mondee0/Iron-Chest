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
/// Tick counter used to cancel the engine's ground-item bob visually.
static DISPLAY_AGE: Component<u32> = Component::named("display_age");
/// Display entities by chest position, so they can be removed when the block is broken even after
/// its block entity is gone.
static DISPLAY_BY_POS: std::sync::LazyLock<Mutex<HashMap<BlockPos, [u64; 20]>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

fn init(r: &mut Registry) {
    r.entity_component(&DISPLAY, [0; 20], 0);
    r.entity_component(&DISPLAY_AGE, 0, 0);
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
        b = b
            .entity(move |e| e.inventory(slots).attach(&DISPLAY).attach(&DISPLAY_AGE))
            .on_break(clear_display);
    } else {
        b = b.entity(move |e| e.inventory(slots));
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

/// Keep one floating item entity per filled display slot (the first twenty slots) of a crystal
/// chest. Weft's item entities spin where they float, so the items look like a display.
fn sync_display(b: &mut SystemBatch<[u64; 20]>) {
    let w = b.world();
    for (id, shown, _) in b.iter_mut() {
        let Some(st) = w.entity(id) else { continue };
        let p = block_pos_of(st.pos);
        let age = w.component(id, &DISPLAY_AGE).unwrap_or(0).wrapping_add(1);
        w.set_component(id, &DISPLAY_AGE, age);
        // Ground items draw at `pos.y + sin(age*2.5)*0.06 + 0.15`; cancel that offset.
        let bob = (age as f32 * 2.5).sin() * 0.06 + 0.15;
        let inv = w.inventory(id);
        let mut keep = [0_u64; 20];
        let n = 20_u32.min(inv.len());
        for slot in 0..n {
            let stack = inv.get(slot);
            if stack.is_empty() {
                continue;
            }
            let angle = slot as f64 * std::f64::consts::TAU / n as f64;
            let at = Vec3 {
                x: p.x as f64 + 0.5 + angle.cos() * 0.28,
                y: p.y as f64 + 0.45 - bob as f64,
                z: p.z as f64 + 0.5 + angle.sin() * 0.28,
            };
            keep[slot as usize] = if shown[slot as usize] != 0 {
                let ent = shown[slot as usize];
                // Hold it in place every tick so gravity cannot pull it out of the chest.
                w.entity_modify(ent).pos(at);
                ent
            } else {
                // A huge pickup delay keeps players from taking the display items.
                w.spawn_with(
                    &ITEM,
                    at,
                    &Spawn::new().stack(stack).pickup_delay(u32::MAX).velocity(Vec3 { x: 0.0, y: 0.0, z: 0.0 }),
                )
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

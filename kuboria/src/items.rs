//! Items, item stacks, inventory, crafting recipes, smelting and block drops.

use crate::blocks::{tile, Block, BLOCK_COUNT};

/// An item id. Ids below 256 are blocks (same number as `Block`), the rest are plain items.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Item(pub u16);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Pickaxe = 0,
    Axe = 1,
    Shovel = 2,
    Sword = 3,
}

impl Item {
    pub const STICK: Item = Item(256);
    pub const COAL: Item = Item(257);
    pub const IRON_INGOT: Item = Item(258);
    pub const GOLD_INGOT: Item = Item(259);
    pub const GEM: Item = Item(260);
    pub const RAW_MEAT: Item = Item(261);
    pub const COOKED_MEAT: Item = Item(262);
    pub const APPLE: Item = Item(263);
    pub const ROTTEN: Item = Item(264);
    pub const SLIMEBALL: Item = Item(265);
    pub const SILK: Item = Item(266);
    pub const GUARDIAN_CORE: Item = Item(267);
    pub const HIDE: Item = Item(268);
    const LAST_MISC: u16 = 268;
    const TOOL_BASE: u16 = 300;
    const ARMOR_BASE: u16 = 400;

    pub fn block(b: Block) -> Item {
        Item(b as u16)
    }

    pub fn tool(kind: ToolKind, tier: u8) -> Item {
        Item(Self::TOOL_BASE + kind as u16 * 4 + tier as u16)
    }

    pub fn is_valid(self) -> bool {
        (1..BLOCK_COUNT as u16).contains(&self.0)
            || (256..=Self::LAST_MISC).contains(&self.0)
            || (Self::TOOL_BASE..Self::TOOL_BASE + 16).contains(&self.0)
            || (Self::ARMOR_BASE..Self::ARMOR_BASE + 16).contains(&self.0)
    }

    /// piece: 0 helmet, 1 chestplate, 2 leggings, 3 boots; tier: 0 hide, 1 iron, 2 gold, 3 crystal
    pub fn armor(piece: u8, tier: u8) -> Item {
        Item(Self::ARMOR_BASE + piece as u16 * 4 + tier as u16)
    }

    pub fn as_armor(self) -> Option<(u8, u8)> {
        if (Self::ARMOR_BASE..Self::ARMOR_BASE + 16).contains(&self.0) {
            let i = self.0 - Self::ARMOR_BASE;
            Some(((i / 4) as u8, (i % 4) as u8))
        } else {
            None
        }
    }

    /// Armor points this piece gives (a full set of the best armor gives 20).
    pub fn armor_points(self) -> u8 {
        match self.as_armor() {
            Some((piece, tier)) => [[1, 2, 2, 3], [3, 6, 5, 8], [2, 5, 3, 6], [1, 2, 1, 3]][piece as usize][tier as usize],
            None => 0,
        }
    }

    pub fn as_block(self) -> Option<Block> {
        if self.0 > 0 && self.0 < BLOCK_COUNT as u16 {
            Some(Block::from_u8(self.0 as u8))
        } else {
            None
        }
    }

    pub fn as_tool(self) -> Option<(ToolKind, u8)> {
        if (Self::TOOL_BASE..Self::TOOL_BASE + 16).contains(&self.0) {
            let i = self.0 - Self::TOOL_BASE;
            let kind = match i / 4 {
                0 => ToolKind::Pickaxe,
                1 => ToolKind::Axe,
                2 => ToolKind::Shovel,
                _ => ToolKind::Sword,
            };
            Some((kind, (i % 4) as u8))
        } else {
            None
        }
    }

    pub fn name(self) -> String {
        if let Some(b) = self.as_block() {
            return b.name().to_string();
        }
        if let Some((kind, tier)) = self.as_tool() {
            let k = match kind {
                ToolKind::Pickaxe => ["Деревянная кирка", "Каменная кирка", "Железная кирка", "Кристальная кирка"],
                ToolKind::Axe => ["Деревянный топор", "Каменный топор", "Железный топор", "Кристальный топор"],
                ToolKind::Shovel => ["Деревянная лопата", "Каменная лопата", "Железная лопата", "Кристальная лопата"],
                ToolKind::Sword => ["Деревянный меч", "Каменный меч", "Железный меч", "Кристальный меч"],
            };
            return k[tier as usize].to_string();
        }
        if let Some((piece, tier)) = self.as_armor() {
            let mat = ["Кожан", "Железн", "Золот", "Кристальн"][tier as usize];
            return match piece {
                0 => format!("{}ый шлем", mat),
                1 => format!("{}ый нагрудник", mat),
                2 => format!("{}ые поножи", mat),
                _ => format!("{}ые ботинки", mat),
            };
        }
        match self {
            Item::STICK => "Палка",
            Item::COAL => "Уголь",
            Item::IRON_INGOT => "Железный слиток",
            Item::GOLD_INGOT => "Золотой слиток",
            Item::GEM => "Кристалл",
            Item::RAW_MEAT => "Сырое мясо",
            Item::COOKED_MEAT => "Жареное мясо",
            Item::APPLE => "Яблоко",
            Item::ROTTEN => "Гнилая плоть",
            Item::SLIMEBALL => "Слизь",
            Item::SILK => "Паучий шёлк",
            Item::GUARDIAN_CORE => "Сердце Стража",
            Item::HIDE => "Шкура",
            _ => "?",
        }
        .to_string()
    }

    /// Atlas tile used for the inventory icon. Blocks return None (drawn as a block).
    pub fn icon_tile(self) -> u16 {
        if let Some(b) = self.as_block() {
            let t = b.tiles();
            return if b.shape() == crate::blocks::Shape::Cube { t[2] } else { t[0] };
        }
        if let Some((kind, tier)) = self.as_tool() {
            return tile::TOOLS + kind as u16 * 4 + tier as u16;
        }
        if let Some((piece, tier)) = self.as_armor() {
            return tile::ARMOR + piece as u16 * 4 + tier as u16;
        }
        match self {
            Item::STICK => tile::STICK,
            Item::COAL => tile::COAL_ITEM,
            Item::IRON_INGOT => tile::IRON_INGOT,
            Item::GOLD_INGOT => tile::GOLD_INGOT,
            Item::GEM => tile::GEM,
            Item::RAW_MEAT => tile::RAW_MEAT,
            Item::COOKED_MEAT => tile::COOKED_MEAT,
            Item::APPLE => tile::APPLE,
            Item::ROTTEN => tile::ROTTEN,
            Item::SLIMEBALL => tile::SLIMEBALL,
            Item::SILK => tile::SILK,
            Item::GUARDIAN_CORE => tile::GUARDIAN_CORE,
            Item::HIDE => tile::HIDE,
            _ => tile::STICK,
        }
    }

    pub fn max_stack(self) -> u8 {
        if self.as_tool().is_some() || self.as_armor().is_some() || self == Item::block(Block::Bed) { 1 } else { 64 }
    }

    pub fn max_durability(self) -> u16 {
        if let Some((piece, tier)) = self.as_armor() {
            let base = [5u16, 15, 7, 33][tier as usize];
            return base * [11u16, 16, 15, 13][piece as usize];
        }
        match self.as_tool() {
            Some((_, tier)) => [59, 131, 250, 1561][tier as usize],
            None => 0,
        }
    }

    /// Hunger points restored, if edible.
    pub fn food(self) -> Option<i32> {
        match self {
            Item::APPLE => Some(4),
            Item::RAW_MEAT => Some(3),
            Item::COOKED_MEAT => Some(8),
            Item::ROTTEN => Some(4),
            _ => None,
        }
    }

    pub fn attack_damage(self) -> f32 {
        match self.as_tool() {
            Some((ToolKind::Sword, t)) => 4.0 + t as f32,
            Some((ToolKind::Axe, t)) => 3.0 + t as f32,
            Some((ToolKind::Pickaxe, t)) => 2.0 + t as f32,
            Some((ToolKind::Shovel, t)) => 1.0 + t as f32,
            None => 1.0,
        }
    }

    /// Seconds of furnace fuel.
    pub fn burn_time(self) -> f32 {
        match self {
            Item::COAL => 80.0,
            Item::STICK => 5.0,
            _ => match self.as_block() {
                Some(Block::Log | Block::Planks | Block::CraftingTable | Block::Chest) => 15.0,
                _ => 0.0,
            },
        }
    }

    /// Everything a creative player can pick from.
    pub fn creative_list() -> Vec<Item> {
        let mut v: Vec<Item> = (1..BLOCK_COUNT).map(|b| Item(b as u16)).collect();
        v.extend((256..=Self::LAST_MISC).map(Item));
        v.extend((0..16).map(|i| Item(Self::TOOL_BASE + i)));
        v.extend((0..16).map(|i| Item(Self::ARMOR_BASE + i)));
        v
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stack {
    pub item: Item,
    pub count: u8,
    /// Uses so far (tools only).
    pub damage: u16,
}

impl Stack {
    pub fn new(item: Item, count: u8) -> Stack {
        Stack { item, count, damage: 0 }
    }
    pub fn one(item: Item) -> Stack {
        Stack::new(item, 1)
    }
}

pub type Slot = Option<Stack>;

/// 36 slots: 0..9 hotbar, 9..36 main inventory.
#[derive(Clone)]
pub struct Inventory {
    pub slots: [Slot; 36],
    /// helmet, chestplate, leggings, boots
    pub armor: [Slot; 4],
}

impl Inventory {
    pub fn new() -> Inventory {
        Inventory { slots: [None; 36], armor: [None; 4] }
    }

    pub fn armor_points(&self) -> u8 {
        self.armor.iter().flatten().map(|s| s.item.armor_points()).sum()
    }

    /// Wears every armor piece by one hit. Returns true if any piece broke.
    pub fn wear_armor(&mut self) -> bool {
        let mut broke = false;
        for a in self.armor.iter_mut() {
            if let Some(s) = a {
                s.damage += 1;
                if s.damage >= s.item.max_durability() {
                    *a = None;
                    broke = true;
                }
            }
        }
        broke
    }

    /// Adds a stack, merging where possible. Returns how many items did not fit.
    pub fn add(&mut self, mut st: Stack) -> u8 {
        let max = st.item.max_stack();
        if max > 1 {
            for s in self.slots.iter_mut().flatten() {
                if s.item == st.item && s.count < max {
                    let n = (max - s.count).min(st.count);
                    s.count += n;
                    st.count -= n;
                    if st.count == 0 {
                        return 0;
                    }
                }
            }
        }
        for s in self.slots.iter_mut() {
            if s.is_none() {
                *s = Some(st);
                return 0;
            }
        }
        st.count
    }

    pub fn take_one(&mut self, i: usize) {
        if let Some(s) = &mut self.slots[i] {
            s.count -= 1;
            if s.count == 0 {
                self.slots[i] = None;
            }
        }
    }

    /// Damage a tool in slot i by one use; it breaks when worn out. Returns true if it broke.
    pub fn wear(&mut self, i: usize) -> bool {
        if let Some(s) = &mut self.slots[i] {
            let max = s.item.max_durability();
            if max > 0 {
                s.damage += 1;
                if s.damage >= max {
                    self.slots[i] = None;
                    return true;
                }
            }
        }
        false
    }
}

// ---------------- mining ----------------

fn preferred_tool(b: Block) -> Option<ToolKind> {
    use Block::*;
    match b {
        Stone | Cobble | CoalOre | IronOre | GoldOre | Crystal | Sandstone | Brick | StoneBrick | Furnace
        | Obsidian | Altar | Ice | Hellstone | IronBlock | GoldBlock | CrystalBlock | Gate | Glowstone => {
            Some(ToolKind::Pickaxe)
        }
        Log | Planks | CraftingTable | Chest | Bed => Some(ToolKind::Axe),
        Dirt | Grass | Sand | Gravel | Snow | SnowGrass | Clay | Ash => Some(ToolKind::Shovel),
        _ => None,
    }
}

/// Minimum pickaxe tier for the block to drop anything (None = hand is fine).
fn required_tier(b: Block) -> Option<u8> {
    use Block::*;
    match b {
        Stone | Cobble | CoalOre | Sandstone | Brick | StoneBrick | Furnace | Hellstone | Gate => Some(0),
        IronOre | GoldOre | IronBlock | GoldBlock | CrystalBlock => Some(1),
        Crystal => Some(2),
        Obsidian | Altar => Some(3),
        _ => None,
    }
}

/// (seconds to break, whether it drops) for a survival player holding `held`.
pub fn break_info(b: Block, held: Option<Item>) -> (f32, bool) {
    let hard = b.hardness();
    if hard < 0.0 {
        return (f32::INFINITY, false);
    }
    let tool = held.and_then(|i| i.as_tool());
    let mut speed = 1.0;
    if let (Some(pref), Some((kind, tier))) = (preferred_tool(b), tool) {
        if pref == kind {
            speed = [2.0, 4.0, 6.0, 8.0][tier as usize];
        }
    }
    let mut ok = true;
    if let Some(min) = required_tier(b) {
        ok = matches!(tool, Some((ToolKind::Pickaxe, t)) if t >= min);
    }
    let mut time = hard / speed;
    if !ok {
        time *= 3.3;
    }
    (time, ok)
}

/// What a broken block drops. `r` is a random number in [0, 1).
pub fn block_drops(b: Block, r: f32) -> Vec<Stack> {
    use Block::*;
    let one = |i: Item| vec![Stack::one(i)];
    match b {
        Air | Water | Lava | Bedrock | TallGrass | Glass | Ice => vec![],
        Stone => one(Item::block(Cobble)),
        Grass | SnowGrass => one(Item::block(Dirt)),
        CoalOre => one(Item::COAL),
        Crystal => one(Item::GEM),
        Leaves => {
            if r < 0.06 {
                one(Item::APPLE)
            } else {
                vec![]
            }
        }
        b => one(Item::block(b)),
    }
}

// ---------------- crafting ----------------

pub struct Recipe {
    pub w: usize,
    pub h: usize,
    pub pattern: Vec<Option<Item>>,
    pub out: Stack,
}

fn recipe(rows: &[&str], key: &[(char, Item)], out: Item, count: u8) -> Recipe {
    let h = rows.len();
    let w = rows[0].len();
    let mut pattern = Vec::new();
    for r in rows {
        for c in r.chars() {
            pattern.push(key.iter().find(|(k, _)| *k == c).map(|(_, i)| *i));
        }
    }
    Recipe { w, h, pattern, out: Stack::new(out, count) }
}

pub fn recipes() -> Vec<Recipe> {
    use Block::*;
    let b = Item::block;
    let s = Item::STICK;
    let mut v = vec![
        recipe(&["L"], &[('L', b(Log))], b(Planks), 4),
        recipe(&["P", "P"], &[('P', b(Planks))], s, 4),
        recipe(&["PP", "PP"], &[('P', b(Planks))], b(CraftingTable), 1),
        recipe(&["CCC", "C.C", "CCC"], &[('C', b(Cobble))], b(Furnace), 1),
        recipe(&["PPP", "P.P", "PPP"], &[('P', b(Planks))], b(Chest), 1),
        recipe(&["SS", "SS"], &[('S', b(Stone))], b(StoneBrick), 4),
        recipe(&["SS", "SS"], &[('S', b(Sand))], b(Sandstone), 1),
        recipe(&["SS", "SS"], &[('S', b(Snow))], b(Ice), 1),
        recipe(&["GCG", "OOO"], &[('G', Item::GOLD_INGOT), ('C', Item::GEM), ('O', b(Obsidian))], b(Altar), 1),
        recipe(&["C", "S"], &[('C', Item::COAL), ('S', s)], b(Torch), 4),
        recipe(&["HHH", "PPP"], &[('H', Item::HIDE), ('P', b(Planks))], b(Bed), 1),
        recipe(&["OGO", "GCG", "OGO"], &[('O', b(Obsidian)), ('G', Item::GOLD_INGOT), ('C', Item::GEM)], b(Gate), 1),
        recipe(&["III", "III", "III"], &[('I', Item::IRON_INGOT)], b(IronBlock), 1),
        recipe(&["III", "III", "III"], &[('I', Item::GOLD_INGOT)], b(GoldBlock), 1),
        recipe(&["III", "III", "III"], &[('I', Item::GEM)], b(CrystalBlock), 1),
        recipe(&["B"], &[('B', b(IronBlock))], Item::IRON_INGOT, 9),
        recipe(&["B"], &[('B', b(GoldBlock))], Item::GOLD_INGOT, 9),
        recipe(&["B"], &[('B', b(CrystalBlock))], Item::GEM, 9),
    ];
    let mats = [b(Planks), b(Cobble), Item::IRON_INGOT, Item::GEM];
    for (tier, m) in mats.iter().enumerate() {
        let t = tier as u8;
        let k = [('M', *m), ('S', s)];
        v.push(recipe(&["MMM", ".S.", ".S."], &k, Item::tool(ToolKind::Pickaxe, t), 1));
        v.push(recipe(&["MM", "MS", ".S"], &k, Item::tool(ToolKind::Axe, t), 1));
        v.push(recipe(&["M", "S", "S"], &k, Item::tool(ToolKind::Shovel, t), 1));
        v.push(recipe(&["M", "M", "S"], &k, Item::tool(ToolKind::Sword, t), 1));
    }
    let armor_mats = [Item::HIDE, Item::IRON_INGOT, Item::GOLD_INGOT, Item::GEM];
    let shapes: [&[&str]; 4] = [&["MMM", "M.M"], &["M.M", "MMM", "MMM"], &["MMM", "M.M", "M.M"], &["M.M", "M.M"]];
    for (tier, m) in armor_mats.iter().enumerate() {
        for (piece, shape) in shapes.iter().enumerate() {
            v.push(recipe(shape, &[('M', *m)], Item::armor(piece as u8, tier as u8), 1));
        }
    }
    v
}

/// Finds the result for a square crafting grid (size 2 or 3).
pub fn craft(grid: &[Slot], size: usize, recipes: &[Recipe]) -> Option<Stack> {
    // bounding box of filled cells
    let (mut x0, mut y0, mut x1, mut y1) = (size, size, 0, 0);
    for y in 0..size {
        for x in 0..size {
            if grid[y * size + x].is_some() {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 == 0 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    for r in recipes {
        if r.w != w || r.h != h {
            continue;
        }
        for mirror in [false, true] {
            let ok = (0..h).all(|y| {
                (0..w).all(|x| {
                    let px = if mirror { w - 1 - x } else { x };
                    let want = r.pattern[y * w + px];
                    let have = grid[(y0 + y) * size + x0 + x].map(|s| s.item);
                    want == have
                })
            });
            if ok {
                return Some(r.out);
            }
        }
    }
    None
}

pub fn smelt_result(i: Item) -> Option<Item> {
    use Block::*;
    Some(match i.as_block() {
        Some(IronOre) => Item::IRON_INGOT,
        Some(GoldOre) => Item::GOLD_INGOT,
        Some(Sand) => Item::block(Glass),
        Some(Cobble) => Item::block(Stone),
        Some(Clay) => Item::block(Brick),
        Some(Log) => Item::COAL,
        _ => match i {
            Item::RAW_MEAT => Item::COOKED_MEAT,
            _ => return None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickaxe_recipe_matches_anywhere_in_grid() {
        let rs = recipes();
        let p = Some(Stack::one(Item::block(Block::Planks)));
        let s = Some(Stack::one(Item::STICK));
        let grid = [p, p, p, None, s, None, None, s, None];
        assert_eq!(craft(&grid, 3, &rs).unwrap().item, Item::tool(ToolKind::Pickaxe, 0));
        // planks in a 2x2 grid corner -> sticks
        let grid2 = [None, p, None, p];
        assert_eq!(craft(&grid2, 2, &rs).unwrap().item, Item::STICK);
        // axe mirrored
        let grid3 = [p, p, None, s, p, None, s, None, None];
        assert_eq!(craft(&grid3, 3, &rs).unwrap().item, Item::tool(ToolKind::Axe, 0));
    }

    #[test]
    fn stone_needs_a_pickaxe() {
        assert!(!break_info(Block::Stone, None).1);
        assert!(break_info(Block::Stone, Some(Item::tool(ToolKind::Pickaxe, 0))).1);
        assert!(!break_info(Block::Crystal, Some(Item::tool(ToolKind::Pickaxe, 1))).1);
    }

    #[test]
    fn inventory_merges_stacks() {
        let mut inv = Inventory::new();
        assert_eq!(inv.add(Stack::new(Item::COAL, 40)), 0);
        assert_eq!(inv.add(Stack::new(Item::COAL, 40)), 0);
        assert_eq!(inv.slots[0].unwrap().count, 64);
        assert_eq!(inv.slots[1].unwrap().count, 16);
    }
}

#[cfg(test)]
mod armor_tests {
    use super::*;

    #[test]
    fn armor_and_torch_recipes() {
        let rs = recipes();
        let i = Some(Stack::one(Item::IRON_INGOT));
        let chest = [i, None, i, i, i, i, i, i, i];
        let out = craft(&chest, 3, &rs).unwrap().item;
        assert_eq!(out.as_armor(), Some((1, 1)));
        assert_eq!(out.armor_points(), 6);
        let c = Some(Stack::one(Item::COAL));
        let st = Some(Stack::one(Item::STICK));
        let torch = craft(&[c, None, st, None], 2, &rs).unwrap();
        assert_eq!(torch.item, Item::block(Block::Torch));
        assert_eq!(torch.count, 4);
    }
}

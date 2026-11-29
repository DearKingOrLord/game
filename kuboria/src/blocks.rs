//! Block types and their properties.

#[repr(u8)]
#[allow(dead_code)] // some variants are only created via from_u8
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Block {
    Air = 0,
    Grass,
    Dirt,
    Stone,
    Cobble,
    Sand,
    Water,
    Log,
    Leaves,
    Planks,
    Glass,
    Brick,
    SnowGrass,
    Gravel,
    Bedrock,
    CoalOre,
    IronOre,
    GoldOre,
    Crystal,
    Cactus,
    TallGrass,
    RedFlower,
    YellowFlower,
    Sandstone,
    StoneBrick,
    Ice,
    Clay,
    Obsidian,
    Snow,
    CraftingTable,
    Furnace,
    Chest,
    Altar,
    Torch,
    Lava,
    Glowstone,
    Bed,
    IronBlock,
    GoldBlock,
    CrystalBlock,
    Hellstone,
    Ash,
    Gate,
}

pub const BLOCK_COUNT: u8 = 43;

/// Tile indices in the texture atlas (16x16 grid of tiles).
pub mod tile {
    pub const GRASS_TOP: u16 = 0;
    pub const GRASS_SIDE: u16 = 1;
    pub const DIRT: u16 = 2;
    pub const STONE: u16 = 3;
    pub const COBBLE: u16 = 4;
    pub const SAND: u16 = 5;
    pub const WATER: u16 = 6;
    pub const LOG_SIDE: u16 = 7;
    pub const LOG_TOP: u16 = 8;
    pub const LEAVES: u16 = 9;
    pub const PLANKS: u16 = 10;
    pub const GLASS: u16 = 11;
    pub const BRICK: u16 = 12;
    pub const SNOW: u16 = 13;
    pub const SNOW_SIDE: u16 = 14;
    pub const GRAVEL: u16 = 15;
    pub const BEDROCK: u16 = 16;
    pub const COAL: u16 = 17;
    pub const IRON: u16 = 18;
    pub const GOLD: u16 = 19;
    pub const CRYSTAL: u16 = 20;
    pub const CACTUS_SIDE: u16 = 21;
    pub const CACTUS_TOP: u16 = 22;
    pub const TALL_GRASS: u16 = 23;
    pub const RED_FLOWER: u16 = 24;
    pub const YELLOW_FLOWER: u16 = 25;
    pub const SANDSTONE_SIDE: u16 = 26;
    pub const SANDSTONE_TOP: u16 = 27;
    pub const STONE_BRICK: u16 = 28;
    pub const ICE: u16 = 29;
    pub const CLAY: u16 = 30;
    pub const OBSIDIAN: u16 = 31;
    pub const CRACK0: u16 = 32; // 32..=39 crack stages
    pub const TABLE_TOP: u16 = 40;
    pub const TABLE_SIDE: u16 = 41;
    pub const TABLE_FRONT: u16 = 42;
    pub const FURNACE_FRONT: u16 = 43;
    pub const FURNACE_SIDE: u16 = 44;
    pub const FURNACE_TOP: u16 = 45;
    pub const CHEST_FRONT: u16 = 46;
    pub const CHEST_SIDE: u16 = 47;
    pub const CHEST_TOP: u16 = 48;
    pub const ALTAR_TOP: u16 = 49;
    pub const ALTAR_SIDE: u16 = 50;
    pub const MOB_SKIN: u16 = 51;
    pub const TORCH: u16 = 52;
    pub const LAVA: u16 = 53;
    pub const GLOWSTONE: u16 = 54;
    pub const BED_TOP: u16 = 55;
    pub const BED_SIDE: u16 = 56;
    pub const IRON_BLOCK: u16 = 57;
    pub const GOLD_BLOCK: u16 = 58;
    pub const CRYSTAL_BLOCK: u16 = 59;
    pub const HELLSTONE: u16 = 60;
    pub const ASH: u16 = 61;
    pub const GATE: u16 = 62;
    // item icons
    pub const STICK: u16 = 64;
    pub const COAL_ITEM: u16 = 65;
    pub const IRON_INGOT: u16 = 66;
    pub const GOLD_INGOT: u16 = 67;
    pub const GEM: u16 = 68;
    pub const RAW_MEAT: u16 = 69;
    pub const COOKED_MEAT: u16 = 70;
    pub const APPLE: u16 = 71;
    pub const ROTTEN: u16 = 72;
    pub const SLIMEBALL: u16 = 73;
    pub const SILK: u16 = 74;
    pub const GUARDIAN_CORE: u16 = 75;
    pub const HIDE: u16 = 76;
    pub const ARMOR: u16 = 96; // 96..112: piece * 4 + tier
    pub const TOOLS: u16 = 80; // 80..96: kind * 4 + tier
    // HUD icons
    pub const HEART_FULL: u16 = 112;
    pub const HEART_HALF: u16 = 113;
    pub const HEART_EMPTY: u16 = 114;
    pub const FOOD_FULL: u16 = 115;
    pub const FOOD_HALF: u16 = 116;
    pub const FOOD_EMPTY: u16 = 117;
    pub const BUBBLE: u16 = 118;
    pub const ARMOR_ICON: u16 = 119;
    pub const ARMOR_EMPTY: u16 = 120;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    None,
    Cube,
    Cross,
    Liquid,
}

impl Block {
    pub fn from_u8(v: u8) -> Block {
        if v < BLOCK_COUNT {
            // SAFETY: Block is repr(u8) with contiguous discriminants 0..BLOCK_COUNT
            unsafe { std::mem::transmute::<u8, Block>(v) }
        } else {
            Block::Air
        }
    }

    pub fn shape(self) -> Shape {
        match self {
            Block::Air => Shape::None,
            Block::Water | Block::Lava => Shape::Liquid,
            Block::TallGrass | Block::RedFlower | Block::YellowFlower | Block::Torch => Shape::Cross,
            _ => Shape::Cube,
        }
    }

    /// Blocks the player collides with.
    pub fn is_solid(self) -> bool {
        self.shape() == Shape::Cube
    }

    /// Fully opaque cube: hides neighbour faces and casts ambient occlusion.
    pub fn is_opaque(self) -> bool {
        self.is_solid() && !matches!(self, Block::Leaves | Block::Glass | Block::Ice)
    }

    /// Can be targeted by the cursor.
    pub fn is_targetable(self) -> bool {
        !matches!(self, Block::Air | Block::Water | Block::Lava)
    }

    /// Light level (0..=15) this block gives off.
    pub fn light(self) -> u8 {
        match self {
            Block::Torch => 14,
            Block::Lava | Block::Glowstone => 15,
            Block::Gate => 11,
            _ => 0,
        }
    }

    /// Seconds needed to break it by hand. Negative = unbreakable.
    pub fn hardness(self) -> f32 {
        match self {
            Block::Bedrock => -1.0,
            Block::TallGrass | Block::RedFlower | Block::YellowFlower => 0.0,
            Block::Leaves | Block::Snow => 0.3,
            Block::Glass | Block::Ice => 0.45,
            Block::Grass | Block::Dirt | Block::Sand | Block::Gravel | Block::SnowGrass | Block::Clay => 0.75,
            Block::Cactus => 0.6,
            Block::Log | Block::Planks | Block::CraftingTable | Block::Chest => 2.5,
            Block::Stone | Block::Sandstone => 1.5,
            Block::Cobble | Block::Brick | Block::StoneBrick | Block::Furnace => 2.0,
            Block::CoalOre | Block::IronOre | Block::GoldOre | Block::Crystal => 3.0,
            Block::Altar => 4.0,
            Block::Obsidian => 10.0,
            Block::Torch => 0.0,
            Block::Lava => -1.0,
            Block::Glowstone => 0.6,
            Block::Bed => 0.4,
            Block::IronBlock | Block::GoldBlock | Block::CrystalBlock => 4.0,
            Block::Hellstone => 0.8,
            Block::Ash => 0.6,
            Block::Gate => 4.0,
            _ => 0.5,
        }
    }

    /// Tile for each face: [+X, -X, +Y, -Y, +Z, -Z]
    pub fn tiles(self) -> [u16; 6] {
        use tile::*;
        let all = |t| [t; 6];
        let tb = |side, top, bottom| [side, side, top, bottom, side, side];
        match self {
            Block::Air => all(0),
            Block::Grass => tb(GRASS_SIDE, GRASS_TOP, DIRT),
            Block::Dirt => all(DIRT),
            Block::Stone => all(STONE),
            Block::Cobble => all(COBBLE),
            Block::Sand => all(SAND),
            Block::Water => all(WATER),
            Block::Log => tb(LOG_SIDE, LOG_TOP, LOG_TOP),
            Block::Leaves => all(LEAVES),
            Block::Planks => all(PLANKS),
            Block::Glass => all(GLASS),
            Block::Brick => all(BRICK),
            Block::SnowGrass => tb(SNOW_SIDE, SNOW, DIRT),
            Block::Gravel => all(GRAVEL),
            Block::Bedrock => all(BEDROCK),
            Block::CoalOre => all(COAL),
            Block::IronOre => all(IRON),
            Block::GoldOre => all(GOLD),
            Block::Crystal => all(CRYSTAL),
            Block::Cactus => tb(CACTUS_SIDE, CACTUS_TOP, CACTUS_TOP),
            Block::TallGrass => all(TALL_GRASS),
            Block::RedFlower => all(RED_FLOWER),
            Block::YellowFlower => all(YELLOW_FLOWER),
            Block::Sandstone => tb(SANDSTONE_SIDE, SANDSTONE_TOP, SANDSTONE_TOP),
            Block::StoneBrick => all(STONE_BRICK),
            Block::Ice => all(ICE),
            Block::Clay => all(CLAY),
            Block::Obsidian => all(OBSIDIAN),
            Block::Snow => all(SNOW),
            Block::CraftingTable => [TABLE_FRONT, TABLE_SIDE, TABLE_TOP, PLANKS, TABLE_FRONT, TABLE_SIDE],
            Block::Furnace => [FURNACE_FRONT, FURNACE_SIDE, FURNACE_TOP, FURNACE_TOP, FURNACE_SIDE, FURNACE_SIDE],
            Block::Chest => [CHEST_FRONT, CHEST_SIDE, CHEST_TOP, CHEST_TOP, CHEST_SIDE, CHEST_SIDE],
            Block::Altar => tb(ALTAR_SIDE, ALTAR_TOP, OBSIDIAN),
            Block::Torch => all(TORCH),
            Block::Lava => all(LAVA),
            Block::Glowstone => all(GLOWSTONE),
            Block::Bed => tb(BED_SIDE, BED_TOP, PLANKS),
            Block::IronBlock => all(IRON_BLOCK),
            Block::GoldBlock => all(GOLD_BLOCK),
            Block::CrystalBlock => all(CRYSTAL_BLOCK),
            Block::Hellstone => all(HELLSTONE),
            Block::Ash => all(ASH),
            Block::Gate => all(GATE),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Block::Air => "Воздух",
            Block::Grass => "Трава",
            Block::Dirt => "Земля",
            Block::Stone => "Камень",
            Block::Cobble => "Булыжник",
            Block::Sand => "Песок",
            Block::Water => "Вода",
            Block::Log => "Бревно",
            Block::Leaves => "Листва",
            Block::Planks => "Доски",
            Block::Glass => "Стекло",
            Block::Brick => "Кирпич",
            Block::SnowGrass => "Заснеженная трава",
            Block::Gravel => "Гравий",
            Block::Bedrock => "Коренная порода",
            Block::CoalOre => "Угольная руда",
            Block::IronOre => "Железная руда",
            Block::GoldOre => "Золотая руда",
            Block::Crystal => "Кристальная руда",
            Block::Cactus => "Кактус",
            Block::TallGrass => "Высокая трава",
            Block::RedFlower => "Красный цветок",
            Block::YellowFlower => "Жёлтый цветок",
            Block::Sandstone => "Песчаник",
            Block::StoneBrick => "Каменный кирпич",
            Block::Ice => "Лёд",
            Block::Clay => "Глина",
            Block::Obsidian => "Обсидиан",
            Block::Snow => "Снег",
            Block::CraftingTable => "Верстак",
            Block::Furnace => "Печь",
            Block::Chest => "Сундук",
            Block::Altar => "Алтарь Стража",
            Block::Torch => "Факел",
            Block::Lava => "Лава",
            Block::Glowstone => "Светокамень",
            Block::Bed => "Кровать",
            Block::IronBlock => "Железный блок",
            Block::GoldBlock => "Золотой блок",
            Block::CrystalBlock => "Кристальный блок",
            Block::Hellstone => "Адский камень",
            Block::Ash => "Пепел",
            Block::Gate => "Врата Пекла",
        }
    }
}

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
}

pub const BLOCK_COUNT: u8 = 29;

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
            Block::Water => Shape::Liquid,
            Block::TallGrass | Block::RedFlower | Block::YellowFlower => Shape::Cross,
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
        !matches!(self, Block::Air | Block::Water)
    }

    /// Seconds needed to break it by hand. Negative = unbreakable.
    pub fn hardness(self) -> f32 {
        match self {
            Block::Bedrock => -1.0,
            Block::TallGrass | Block::RedFlower | Block::YellowFlower => 0.0,
            Block::Leaves | Block::Snow => 0.25,
            Block::Glass | Block::Ice => 0.35,
            Block::Grass | Block::Dirt | Block::Sand | Block::Gravel | Block::SnowGrass | Block::Clay => 0.55,
            Block::Cactus => 0.4,
            Block::Log | Block::Planks => 1.0,
            Block::Stone | Block::Sandstone => 1.1,
            Block::Cobble | Block::Brick | Block::StoneBrick => 1.3,
            Block::CoalOre | Block::IronOre => 1.6,
            Block::GoldOre | Block::Crystal => 2.0,
            Block::Obsidian => 5.0,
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
        }
    }

    /// Blocks shown in the inventory screen.
    pub fn placeable() -> Vec<Block> {
        (1..BLOCK_COUNT)
            .map(Block::from_u8)
            .filter(|b| !matches!(b, Block::Bedrock))
            .collect()
    }
}

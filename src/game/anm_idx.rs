//! `AnmIdx.hpp` — animation file, sprite and script indices.
//!
//! The C++ header mixes `enum`s with preprocessor constants. Enums become
//! `#[repr(i32)]` enums (their C++ underlying type) and constants become
//! `pub const i32`. All version-gated values are the 1.02h ones: this build
//! satisfies both `BUILT_SINCE(100)` and `BUILT_SINCE(102)`. The discarded
//! alternative is noted where the header had a `#if`.

/// `enum AnmFileIdx` — indices into the loaded ANM archives.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmFileIdx {
    AnmFileText = 0,
    AnmFileAscii = 1,
    AnmFileAsciiS = 2,
    AnmFileCapture = 3,
    AnmFileStageBg = 4,
    AnmFilePlayer = 5,
    AnmFileBullet3 = 6,
    AnmFileBullet4 = 7,
    AnmFileEnemy = 8,
    AnmFileEnemy2 = 9,
    AnmFileUnused1 = 10, // maybe eff00?
    AnmFileEffects = 11,
    AnmFileUnused2 = 12,
    AnmFileFront = 13,
    AnmFileLoading = 14,
    AnmFileFaceCharaA = 15,
    AnmFileFaceCharaB = 16,
    AnmFileFaceCharaC = 17,
    AnmFileFaceStageA = 18,
    AnmFileFaceStageB = 19,
    AnmFileFaceStageC = 20,
    AnmFileTitle01 = 21,
    AnmFileTitle01S = 22,
    AnmFileTitle04S = 23,
    AnmFileTitle02 = 24,
    AnmFileTitle03 = 25,
    AnmFileTitle04 = 26,
    AnmFileSelect01 = 27,
    AnmFileSelect02 = 28,
    AnmFileSelect03 = 29,
    AnmFileSelect04 = 30,
    AnmFileSelect05 = 31,
    AnmFileSlpl00A = 32,
    AnmFileSlpl00B = 33,
    AnmFileSlpl01A = 34,
    AnmFileSlpl01B = 35,
    AnmFileReplay = 36,
    AnmFileResult00 = 37,
    AnmFileResult01 = 38,
    AnmFileResult02 = 39,
    AnmFileResult03 = 40,
    AnmFileMusic00 = 41,
    AnmFileMusic01 = 42,
    AnmFileMusic02 = 43,
    AnmFileStaff01 = 44,
    AnmFileStaff02 = 45,
    AnmFileStaff03 = 46,
}

/// `enum AnmSpriteItem` — item sprites, starting at
/// `ANM_SPRITE_BULLET3_START` (`0x200`).
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmSpriteItem {
    AnmSpriteItemPowerSmall = 0x200,
    AnmSpriteItemPoint = 0x201,
    AnmSpriteItemPowerLarge = 0x202,
    AnmSpriteItemBomb = 0x203,
    AnmSpriteItemPowerFull = 0x204,
    AnmSpriteItem1Up = 0x205,
    AnmSpriteItemStar = 0x206,
    AnmSpriteItemsEnd = 0x207,
}

/// `enum AnmSpriteIndicator` — item indicator sprites, immediately after
/// the item sprites (`ANM_SPRITE_ITEMS_END`).
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmSpriteIndicator {
    AnmSpriteItemPowerSmallIndicator = 0x208,
    AnmSpriteItemPointIndicator = 0x209,
    AnmSpriteItemPowerLargeIndicator = 0x20a,
    AnmSpriteItemBombIndicator = 0x20b,
    AnmSpriteItemPowerFullIndicator = 0x20c,
    AnmSpriteItem1UpIndicator = 0x20d,
    AnmSpriteItemStarIndicator = 0x20e,
    AnmSpriteItemIndicatorsEnd = 0x20f,
}

/// `enum AnmScriptBullet3` — bullet scripts in `bullet3.anm`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptBullet3 {
    AnmScriptBulletPellet = 0x200,
    AnmScriptBulletRingBall = 0x201,
    AnmScriptBulletRice = 0x202,
    AnmScriptBulletBall = 0x203,
    AnmScriptBulletKunai = 0x204,
    AnmScriptBulletShard = 0x205,
    AnmScriptBulletBigBall = 0x206,
    AnmScriptBulletFireball = 0x207,
    AnmScriptBulletDagger = 0x208,
    AnmScriptBulletLineLaser = 0x209,
    AnmScriptBulletBeamLaser = 0x20a,
    AnmScriptBulletDespawnTiny = 0x20b,
    AnmScriptBulletDespawnSmall = 0x20c,
    AnmScriptBulletDespawnLarge = 0x20d,
    AnmScriptBulletSpawnTinyFast = 0x20e,
    AnmScriptBulletSpawnTiny = 0x20f,
    AnmScriptBulletSpawnTinySlow = 0x210,
    AnmScriptBulletSpawnSmallFast = 0x211,
    AnmScriptBulletSpawnSmall = 0x212,
    AnmScriptBulletSpawnSmallSlow = 0x213,
    AnmScriptBulletSpawnLarge = 0x214,
    AnmScriptBulletEnd = 0x215,
}

/// `enum AnmScriptBullet4` — bullet/particle scripts in `bullet4.anm`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptBullet4 {
    AnmScriptBulletBubble = 0x29a,
    AnmScriptBulletDespawnHuge = 0x29b,
    AnmScriptBulletSpawnHuge = 0x29c,
    AnmScriptParticlePop = 0x29d,
    AnmScriptParticleSwirl = 0x29e,
    AnmScriptParticlePopLarge = 0x29f,
    AnmScriptParticleFlashLarge = 0x2a0,
    AnmScriptParticleGlow = 0x2a1,
    AnmScriptParticleDimGlow = 0x2a2,
    AnmScriptParticleSpark = 0x2a3,
    AnmScriptParticleSparkRed = 0x2a4,
    AnmScriptParticleSparkGreen = 0x2a5,
    AnmScriptParticleSparkBlue = 0x2a6,
    AnmScriptParticleSmallSpark = 0x2a7,
    AnmScriptParticleSmallSparkRed = 0x2a8,
    AnmScriptParticleSmallSparkGreen = 0x2a9,
    AnmScriptParticleSmallSparkBlue = 0x2aa,
    AnmScriptParticleFlash = 0x2ab,
    AnmScriptParticleSpellOrbit = 0x2ac,
    AnmScriptParticleDimSpark = 0x2ad,
    AnmScriptParticleScript20 = 0x2ae,
}

/// `enum AnmScriptPlayer` — shared player animations.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptPlayer {
    AnmScriptPlayerIdle = 0x400,
    AnmScriptPlayerMovingLeft = 0x401,
    AnmScriptPlayerStoppingLeft = 0x402,
    AnmScriptPlayerMovingRight = 0x403,
    AnmScriptPlayerStoppingRight = 0x404,
    AnmScriptStardustReverieStarBlue = 0x405,
    AnmScriptStardustReverieStarGreen = 0x406,
    AnmScriptStardustReverieStarRed = 0x407,
    AnmScriptMasterSparkBlue = 0x408,
    AnmScriptMasterSparkGreen = 0x409,
    AnmScriptMasterSparkRed = 0x40a,
    AnmScriptMasterSparkYellow = 0x40b,
}

/// `enum AnmScriptReimu` — Reimu's shots and their hit animations.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptReimu {
    AnmScriptReimuTalisman = 0x440,
    AnmScriptReimuHomingAmulet = 0x441,
    AnmScriptReimuNeedle = 0x442,
    AnmScriptReimuTalismanHit = 0x460,
    AnmScriptReimuHomingAmuletHit = 0x461,
    AnmScriptReimuNeedleHit = 0x462,
}

/// `enum AnmScriptMarisa` — Marisa's shots and their hit animations.
/// Lasers have no hit scripts.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptMarisa {
    AnmScriptMarisaMagic = 0x440,
    AnmScriptMarisaMissileTiny = 0x441,
    AnmScriptMarisaMissileSmall = 0x442,
    AnmScriptMarisaMissileMedium = 0x443,
    AnmScriptMarisaMissileLarge = 0x444,
    AnmScriptMarisaLaserSmall = 0x445,
    AnmScriptMarisaLaserMedium = 0x446,
    AnmScriptMarisaLaserLarge = 0x447,
    AnmScriptMarisaMagicHit = 0x460,
    AnmScriptMarisaMissileTinyHit = 0x461,
    AnmScriptMarisaMissileSmallHit = 0x462,
    AnmScriptMarisaMissileMediumHit = 0x463,
    AnmScriptMarisaMissileLargeHit = 0x464,
}

/// `enum AnmScriptPlayerOption` — left/right options (and a scrapped
/// alternate pair).
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptPlayerOption {
    AnmScriptPlayerOptionLeft = 0x480,
    AnmScriptPlayerOptionRight = 0x481,
    AnmScriptPlayerOptionAltLeft = 0x482,
    AnmScriptPlayerOptionAltRight = 0x483,
}

/// `enum AnmScriptFantasySealOrb` — Fantasy Seal orbs.
///
/// The C++ enum also has `ANM_SCRIPT_FANTASY_SEAL_START` as an alias of the
/// first variant; Rust enums cannot duplicate discriminants, so the alias is
/// exposed as [`AnmScriptFantasySealOrb::START`] and `ANM_SCRIPT_FANTASY_SEAL_START`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptFantasySealOrb {
    AnmScriptFantasySealOrbRed = 0x485,
    AnmScriptFantasySealOrbYellow = 0x486,
    AnmScriptFantasySealOrbGreen = 0x487,
    AnmScriptFantasySealOrbBlue = 0x488,
}

impl AnmScriptFantasySealOrb {
    pub const START: i32 = Self::AnmScriptFantasySealOrbRed as i32;
}

/// `enum AnmScriptEvilSealingCircle` — Evil Sealing Circle directions.
///
/// `ANM_SCRIPT_EVIL_SEALING_CIRCLE_START` aliases the first variant.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptEvilSealingCircle {
    AnmScriptEvilSealingCircleLeft = 0x489,
    AnmScriptEvilSealingCircleUp = 0x48a,
    AnmScriptEvilSealingCircleRight = 0x48b,
    AnmScriptEvilSealingCircleDown = 0x48c,
}

impl AnmScriptEvilSealingCircle {
    pub const START: i32 = Self::AnmScriptEvilSealingCircleLeft as i32;
}

/// `enum AnmScriptFace` — portrait scripts.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptFace {
    AnmScriptFaceStart = 0x4a0,
    AnmScriptFaceBombPortrait = 0x4a1,
    AnmScriptFaceUnused = 0x4a2,
    AnmScriptFaceEnemySpellcardPortrait = 0x4a3,
}

/// `enum AnmScriptFront` — front-layer scripts.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptFront {
    AnmScriptFrontEnemyTextFadeIn = 0x613,
    AnmScriptFrontEnemyTextFadeOut = 0x614,
    AnmScriptFrontUnused = 0x615,
    AnmScriptFrontUnused2 = 0x616,
    AnmScriptFrontBombNameBackground = 0x617,
    AnmScriptFrontEnemySpellcardBackground = 0x618,
}

/// `enum AnmScriptText` — text scripts.
///
/// The result-screen, ending and music-room descriptions share one slot;
/// C++ spells that as three enumerators with the same value, which Rust
/// cannot represent. The aliases are associated constants below.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnmScriptText {
    AnmScriptTextStageName = 0x700,
    AnmScriptTextSongName = 0x701,
    AnmScriptTextDialogueLines = 0x702,
    AnmScriptTextUnused = 0x703,
    AnmScriptTextIntroLines = 0x704,
    AnmScriptTextUnused2 = 0x705,
    AnmScriptTextBombName = 0x706,
    AnmScriptTextEnemySpellcardName = 0x707,
    AnmScriptTextResultscreenCharacterName = 0x708,
}

impl AnmScriptText {
    pub const ENDING_TEXT: i32 = Self::AnmScriptTextResultscreenCharacterName as i32;
    pub const MUSIC_ROOM_DESC: i32 = Self::AnmScriptTextResultscreenCharacterName as i32;
}

// ---------------------------------------------------------------------------
// Preprocessor constants (`#define`s). C++ integer literals have type `int`,
// hence `i32` here.
// ---------------------------------------------------------------------------

pub const ANM_OFFSET_ASCII: i32 = 0x000;
/// `BUILT_SINCE(100)` adds the "PowerUp" text, so 1.02h uses `0x077`.
pub const ANM_OFFSET_ASCIIS: i32 = 0x077;
pub const ANM_OFFSET_ENEMY: i32 = 0x100;
pub const ANM_OFFSET_MUSIC00: i32 = 0x100;
pub const ANM_OFFSET_MUSIC01: i32 = 0x101;
pub const ANM_OFFSET_MUSIC02: i32 = 0x111;
pub const ANM_OFFSET_RESULT00: i32 = 0x100;
pub const ANM_OFFSET_RESULT01: i32 = 0x108;
pub const ANM_OFFSET_RESULT02: i32 = 0x10f;
pub const ANM_OFFSET_RESULT03: i32 = 0x125;
pub const ANM_OFFSET_TITLE01: i32 = 0x100;
pub const ANM_OFFSET_TITLE02: i32 = 0x11b;
pub const ANM_OFFSET_TITLE03: i32 = 0x11f;
pub const ANM_OFFSET_TITLE04: i32 = 0x122;
// `BUILT_SINCE(102)` branch of the header.
pub const ANM_OFFSET_SELECT01: i32 = 0x150;
pub const ANM_OFFSET_SELECT02: i32 = 0x153;
pub const ANM_OFFSET_SELECT05: i32 = 0x155;
pub const ANM_OFFSET_SLPL00A: i32 = 0x156;
pub const ANM_OFFSET_SLPL00B: i32 = 0x157;
pub const ANM_OFFSET_SLPL01A: i32 = 0x158;
pub const ANM_OFFSET_SLPL01B: i32 = 0x159;
pub const ANM_OFFSET_SELECT03: i32 = 0x15a;
pub const ANM_OFFSET_SELECT04: i32 = 0x15c;
pub const ANM_OFFSET_REPLAY: i32 = 0x160;
pub const ANM_OFFSET_TITLE01S: i32 = 0x17a;
pub const ANM_OFFSET_TITLE04S: i32 = 0x195;
pub const ANM_OFFSET_BULLET3: i32 = 0x200;
pub const ANM_OFFSET_BULLET4: i32 = 0x29a;
pub const ANM_OFFSET_EFFECTS: i32 = 0x2b3;
pub const ANM_OFFSET_STAGEBG: i32 = 0x300;
pub const ANM_OFFSET_PLAYER: i32 = 0x400;
pub const ANM_OFFSET_FACE_CHARA_A: i32 = 0x4a0;
pub const ANM_OFFSET_FACE_CHARA_B: i32 = 0x4a2;
pub const ANM_OFFSET_FACE_CHARA_C: i32 = 0x4a4;
pub const ANM_OFFSET_FACE_STAGE_A: i32 = 0x4a8;
pub const ANM_OFFSET_FACE_STAGE_B: i32 = 0x4aa;
pub const ANM_OFFSET_FACE_STAGE_C: i32 = 0x4ab;
pub const ANM_OFFSET_FRONT: i32 = 0x600;
pub const ANM_OFFSET_STAFF01: i32 = 0x600;
pub const ANM_OFFSET_STAFF02: i32 = 0x607;
pub const ANM_OFFSET_STAFF03: i32 = 0x60e;
pub const ANM_OFFSET_LOADING: i32 = 0x619;
pub const ANM_OFFSET_TEXT: i32 = 0x700;
pub const ANM_OFFSET_CAPTURE: i32 = 0x718;

pub const ANM_SPRITE_SCORE_TEXT: i32 = ANM_OFFSET_ASCII;
/// `BUILT_SINCE(100)` adds 1 for "PowerUp" (`0x000 + 11`).
pub const ANM_SPRITE_ASCII_FONT: i32 = ANM_OFFSET_ASCII + 11;
pub const ANM_SPRITE_ASCIIS_FONT: i32 = ANM_OFFSET_ASCIIS + 10;

/// `ANM_SPRITE_ASCII_FONT_SPRITE(c)`
#[must_use]
pub const fn anm_sprite_ascii_font_sprite(c: i32) -> i32 {
    ANM_SPRITE_ASCII_FONT - c
}
/// `ANM_SPRITE_ASCIIS_FONT_SPRITE(c)`
#[must_use]
pub const fn anm_sprite_asciis_font_sprite(c: i32) -> i32 {
    ANM_SPRITE_ASCIIS_FONT - c
}

pub const ANM_SPRITE_TITLE01_START: i32 = ANM_OFFSET_TITLE01;
pub const ANM_SPRITE_TITLE01_END: i32 = 0x11a;
pub const ANM_SPRITE_BULLET3_START: i32 = ANM_OFFSET_BULLET3;
pub const ANM_SPRITE_ITEM_START: i32 = ANM_SPRITE_BULLET3_START;
pub const ANM_SPRITE_ITEM_INDICATORS_START: i32 = AnmSpriteItem::AnmSpriteItemsEnd as i32;

// These stay as constants in C++ because of the gaps between elements.
pub const ANM_SPRITE_BULLET_PELLET: i32 = AnmSpriteIndicator::AnmSpriteItemIndicatorsEnd as i32;
pub const ANM_SPRITE_BULLET_RING_BALL: i32 = ANM_SPRITE_BULLET3_START + 30;
pub const ANM_SPRITE_BULLET_RICE: i32 = ANM_SPRITE_BULLET3_START + 46;
pub const ANM_SPRITE_BULLET_BALL: i32 = ANM_SPRITE_BULLET3_START + 62;
pub const ANM_SPRITE_BULLET_KUNAI: i32 = ANM_SPRITE_BULLET3_START + 78;
pub const ANM_SPRITE_BULLET_SHARD: i32 = ANM_SPRITE_BULLET3_START + 94;
pub const ANM_SPRITE_BULLET_BIG_BALL: i32 = ANM_SPRITE_BULLET3_START + 110;
pub const ANM_SPRITE_BULLET_FIREBALL: i32 = ANM_SPRITE_BULLET3_START + 118;
pub const ANM_SPRITE_BULLET_DAGGER: i32 = ANM_SPRITE_BULLET3_START + 122;
pub const ANM_SPRITE_BULLET_SPAWN_DONUT: i32 = ANM_SPRITE_BULLET3_START + 130;
pub const ANM_SPRITE_BULLET_SPAWN_BALL: i32 = ANM_SPRITE_BULLET3_START + 135;
pub const ANM_SPRITE_BULLET_SPAWN_BIG_BALL: i32 = ANM_SPRITE_BULLET3_START + 140;
pub const ANM_SPRITE_BULLET_LASER_CHUNK: i32 = ANM_SPRITE_BULLET3_START + 146;
pub const ANM_SPRITE_BULLET3_END: i32 = 0x299;

pub const ANM_SPRITE_FACE_STAGE_START: i32 = ANM_OFFSET_FACE_STAGE_A;

pub const ANM_SCRIPT_ENEMY_START: i32 = ANM_OFFSET_ENEMY;
pub const ANM_SCRIPT_ENEMY_END: i32 = 0x1a5;
pub const ANM_SCRIPT_RESULT00_START: i32 = ANM_OFFSET_RESULT00;
pub const ANM_SCRIPT_TITLE01_START: i32 = ANM_OFFSET_TITLE01;
pub const ANM_SCRIPT_TITLE02_START: i32 = ANM_OFFSET_TITLE02;
pub const ANM_SCRIPT_TITLE03_START: i32 = ANM_OFFSET_TITLE03;
pub const ANM_SCRIPT_TITLE04_START: i32 = ANM_OFFSET_TITLE04;
pub const ANM_SCRIPT_SELECT01_START: i32 = ANM_OFFSET_SELECT01;
pub const ANM_SCRIPT_SELECT01_END: i32 = ANM_OFFSET_REPLAY - 1;
pub const ANM_SCRIPT_REPLAY_START: i32 = ANM_OFFSET_REPLAY;
pub const ANM_SCRIPT_REPLAY_END: i32 = ANM_OFFSET_TITLE01S - 1;
pub const ANM_SCRIPT_BULLET3_START: i32 = ANM_OFFSET_BULLET3;
pub const ANM_SCRIPT_ITEMS_START: i32 = AnmScriptBullet3::AnmScriptBulletEnd as i32;
pub const ANM_SCRIPT_BULLET4_START: i32 = ANM_OFFSET_BULLET4;
pub const ANM_SCRIPT_EFFECTS_SPELLCARD_BACKGROUND: i32 = ANM_OFFSET_EFFECTS;

pub const ANM_SCRIPT_PLAYER_START: i32 = ANM_OFFSET_PLAYER;
pub const ANM_SCRIPT_STARDUST_REVERIE_START: i32 =
    AnmScriptPlayer::AnmScriptStardustReverieStarBlue as i32;
pub const ANM_SCRIPT_MASTER_SPARK_START: i32 = AnmScriptPlayer::AnmScriptMasterSparkBlue as i32;
pub const ANM_SCRIPT_PLAYER_BULLET_HIT_OFFSET: i32 = 32;
pub const ANM_SCRIPT_FANTASY_SEAL_START: i32 = AnmScriptFantasySealOrb::START;
pub const ANM_SCRIPT_EVIL_SEALING_CIRCLE_START: i32 = AnmScriptEvilSealingCircle::START;
pub const ANM_SCRIPT_PLAYER_END: i32 =
    AnmScriptEvilSealingCircle::AnmScriptEvilSealingCircleDown as i32;

pub const ANM_SCRIPT_FRONT_START: i32 = ANM_OFFSET_FRONT;
pub const ANM_SCRIPT_LOADING_SHOW_LOADING_SCREEN: i32 = ANM_OFFSET_LOADING;
pub const ANM_SCRIPT_TEXT_END: i32 = 0x717;
pub const ANM_SCRIPT_CAPTURE_START: i32 = ANM_OFFSET_CAPTURE;
pub const ANM_SCRIPT_CAPTURE_PAUSE_BG: i32 = ANM_SCRIPT_CAPTURE_START + 0;
pub const ANM_SCRIPT_CAPTURE_END: i32 = 0x718;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_enum_discriminants() {
        assert_eq!(AnmFileIdx::AnmFileText as i32, 0);
        assert_eq!(AnmFileIdx::AnmFilePlayer as i32, 5);
        assert_eq!(AnmFileIdx::AnmFileEffects as i32, 11);
        // The C++ header orders Title01S/Title04S before Title02.
        assert_eq!(AnmFileIdx::AnmFileTitle01S as i32, 22);
        assert_eq!(AnmFileIdx::AnmFileTitle04S as i32, 23);
        assert_eq!(AnmFileIdx::AnmFileTitle02 as i32, 24);
        assert_eq!(AnmFileIdx::AnmFileStaff03 as i32, 46);
    }

    #[test]
    fn sprite_and_script_ranges() {
        assert_eq!(AnmSpriteItem::AnmSpriteItemPowerSmall as i32, 0x200);
        assert_eq!(AnmSpriteItem::AnmSpriteItemsEnd as i32, 0x207);
        assert_eq!(AnmSpriteIndicator::AnmSpriteItemIndicatorsEnd as i32, 0x20f);
        assert_eq!(AnmScriptBullet3::AnmScriptBulletEnd as i32, 0x215);
        assert_eq!(AnmScriptBullet4::AnmScriptBulletBubble as i32, 0x29a);
        assert_eq!(AnmScriptBullet4::AnmScriptParticleScript20 as i32, 0x2ae);
        assert_eq!(AnmScriptPlayer::AnmScriptMasterSparkYellow as i32, 0x40b);
    }

    #[test]
    fn aliases_and_hit_offsets() {
        assert_eq!(AnmScriptReimu::AnmScriptReimuTalismanHit as i32, 0x460);
        assert_eq!(
            AnmScriptMarisa::AnmScriptMarisaMissileLargeHit as i32,
            0x464
        );
        assert_eq!(AnmScriptFantasySealOrb::START, 0x485);
        assert_eq!(AnmScriptEvilSealingCircle::START, 0x489);
        assert_eq!(
            AnmScriptText::ENDING_TEXT,
            AnmScriptText::AnmScriptTextResultscreenCharacterName as i32
        );
        assert_eq!(AnmScriptText::MUSIC_ROOM_DESC, AnmScriptText::ENDING_TEXT);
        assert_eq!(ANM_SCRIPT_PLAYER_BULLET_HIT_OFFSET, 32);
    }

    #[test]
    fn version_gated_and_derived_constants() {
        assert_eq!(ANM_OFFSET_ASCIIS, 0x077);
        assert_eq!(ANM_SPRITE_ASCII_FONT, 11);
        assert_eq!(ANM_SPRITE_ASCIIS_FONT, 0x081);
        assert_eq!(ANM_OFFSET_REPLAY, 0x160);
        assert_eq!(ANM_SCRIPT_SELECT01_END, 0x15f);
        assert_eq!(ANM_SCRIPT_REPLAY_END, 0x179);
        // ANM_SPRITE_ITEM_INDICATORS_END is the last indicator sprite (0x20f).
        assert_eq!(ANM_SPRITE_BULLET_PELLET, 0x20f);
        assert_eq!(anm_sprite_ascii_font_sprite(1), 10);
        assert_eq!(anm_sprite_asciis_font_sprite(1), 0x080);
    }
}

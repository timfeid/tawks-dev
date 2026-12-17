use std::sync::OnceLock;

use super::CHAMPIONS;

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct ChampionSkin {
    pub champion_index: usize,
    pub champion: String,
    pub champion_name: String,
    pub slot: u8,
    pub slug: String,
    pub product_id: String,
    pub name: String,
    pub tier: String,
    pub price: u32,
    pub icon: String,
    pub description: String,
    pub rig: [String; 6],
    pub fx: [String; 5],
    /// Optional bespoke `.glb` model path (relative to `assets/` or CDN skin key),
    /// upgrading a skin from a flat chroma to a true Epic/Legendary champion model.
    #[serde(default)]
    pub model_glb: Option<String>,
    /// When true (or automatically whenever the loaded mesh carries an authored
    /// albedo texture), preserve hand-painted PBR maps instead of flat slot tinting.
    #[serde(default)]
    pub preserve_pbr: bool,
    /// Optional named ability VFX theme override (e.g. `"infernal"`, `"mecha"`, `"spirit"`).
    #[serde(default)]
    pub fx_theme: Option<String>,
    /// Optional `StudioSfxBank` key prefix for skin-specific ability SFX & VO.
    #[serde(default)]
    pub sfx_prefix: Option<String>,
    /// Optional splash/loading card art asset path.
    #[serde(default)]
    pub splash_art: Option<String>,
}

impl ChampionSkin {
    /// True when this skin ships a dedicated 3D mesh rather than a base-rig chroma.
    pub fn has_custom_model(&self) -> bool {
        self.model_glb.as_deref().is_some_and(|p| !p.trim().is_empty())
    }
}

static SKINS: OnceLock<Vec<ChampionSkin>> = OnceLock::new();

pub fn all_skins() -> &'static [ChampionSkin] {
    SKINS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../canvases/src/party/snowdrift/skins.json"))
            .expect("invalid snowdrift skins.json")
    })
}

pub fn skins_for_champion(champ: usize) -> [&'static ChampionSkin; 2] {
    let idx = champ % CHAMPIONS.len();
    let skins = all_skins();
    let slot1 = skins
        .iter()
        .find(|s| s.champion_index == idx && s.slot == 1)
        .expect("missing slot 1 skin for champion");
    let slot2 = skins
        .iter()
        .find(|s| s.champion_index == idx && s.slot == 2)
        .expect("missing slot 2 skin for champion");
    [slot1, slot2]
}

pub fn champion_skin(champ: usize, slot: u8) -> Option<&'static ChampionSkin> {
    if !(1..=2).contains(&slot) {
        return None;
    }
    let idx = champ % CHAMPIONS.len();
    all_skins()
        .iter()
        .find(|s| s.champion_index == idx && s.slot == slot)
}

pub fn parse_hex_rgb(hex: &str) -> [f32; 3] {
    let raw = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    if raw.len() != 6 {
        return [0.0, 0.0, 0.0];
    }
    let parse = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&raw[range], 16)
            .map(|v| f32::from(v) / 255.0)
            .unwrap_or(0.0)
    };
    [parse(0..2), parse(2..4), parse(4..6)]
}

pub fn unlocked_skins_from_wardrobe(owned: &[String]) -> Vec<u8> {
    let mut mask = vec![0u8; CHAMPIONS.len()];
    for skin in all_skins() {
        if !(1..=2).contains(&skin.slot) || skin.champion_index >= CHAMPIONS.len() {
            continue;
        }
        let matches = |champ_slug: &str| {
            let short = format!("skin-{champ_slug}-{}", skin.slug);
            let full = format!("tawkathon-skin-{champ_slug}-{}", skin.slug);
            owned.iter().any(|id| id == &short || id == &full)
        };
        if matches(&skin.champion)
            || owned.iter().any(|id| id == &skin.product_id)
            || super::champion_legacy_slugs(skin.champion_index)
                .iter()
                .any(|legacy| matches(legacy))
        {
            mask[skin.champion_index] |= 1u8 << (skin.slot - 1);
        }
    }
    mask
}

pub fn is_skin_unlocked(mask: Option<&[u8]>, champ: usize, slot: u8) -> bool {
    if slot == 0 {
        return true;
    }
    if slot > 2 {
        return false;
    }
    match mask {
        None => true,
        Some(m) => {
            let bits = m.get(champ % CHAMPIONS.len()).copied().unwrap_or(0);
            (bits & (1u8 << (slot - 1))) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epic_and_legendary_skin_fields_deserialize_and_default_cleanly() {
        // Legacy chroma skins in skins.json still parse with defaults.
        assert!(!all_skins().is_empty());
        let chroma = all_skins()
            .iter()
            .find(|s| s.model_glb.is_none())
            .expect("at least one legacy chroma skin should exist");
        assert!(!chroma.has_custom_model());
        assert!(!chroma.preserve_pbr);
        assert!(all_skins()[0].has_custom_model());
        assert!(all_skins()[0].preserve_pbr);

        // New League-tier skin entry with bespoke GLB, PBR preservation, FX, SFX, and splash.
        let epic: ChampionSkin = serde_json::from_str(r##"{
            "champion_index": 0,
            "champion": "cinderfox",
            "champion_name": "Cinderfox",
            "slot": 2,
            "slug": "infernal-kitsune",
            "product_id": "tawkathon-skin-cinderfox-infernal-kitsune",
            "name": "Infernal Kitsune",
            "tier": "legendary",
            "price": 1820,
            "icon": "fox",
            "description": "Nine-tailed ember spirit.",
            "rig": ["#111111","#222222","#333333","#444444","#555555","#666666"],
            "fx": ["#ff4400","#ff8800","#ffcc00","#ffffff","#440000"],
            "model_glb": "crownfall/skins/cinderfox_infernal.glb",
            "preserve_pbr": true,
            "fx_theme": "infernal",
            "sfx_prefix": "cinderfox_infernal",
            "splash_art": "crownfall/splash/cinderfox_infernal.png"
        }"##).expect("epic skin JSON must parse");
        assert!(epic.has_custom_model());
        assert!(epic.preserve_pbr);
        assert_eq!(epic.fx_theme.as_deref(), Some("infernal"));
        assert_eq!(epic.sfx_prefix.as_deref(), Some("cinderfox_infernal"));
        assert_eq!(epic.splash_art.as_deref(), Some("crownfall/splash/cinderfox_infernal.png"));
    }
}

//! Reads the game's materials (`*.vmat_c`) as far as a preview needs them:
//! the color texture and what is done to it, glowing parts, and how
//! see-through parts are cut out or blended.

use crate::kv3::{self, Node};
use crate::resource::Resource;

/// How a surface covers what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    #[default]
    Solid,
    /// By the texture's opacity.
    Mix,
    /// Added on top, like light.
    Add,
    /// What is behind it shines through, in its color.
    Glass,
}

/// A material's textures are paths (`....vtex`), empty when it has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Material {
    pub color: String,
    /// Red and green: the direction a pixel faces.
    pub normal: String,
    /// Red: how much light reaches a pixel.
    pub occlusion: String,
    /// Red: how much a pixel glows.
    pub glow: String,
    /// Red: how much of the tint a pixel takes.
    pub tint_mask: String,
    pub tint: [f32; 3],
    /// Contrast, saturation and brightness of the color texture.
    pub adjust: [f32; 3],
    pub glow_tint: [f32; 3],
    pub glow_scale: f32,
    /// How much of the color texture is in the glow, 0 to 1.
    pub glow_color: f32,
    /// Pixels less opaque than this are not drawn.
    pub cut: Option<f32>,
    pub blend: Blend,
    /// How much of it is there; of glass, how much shines through.
    pub opacity: f32,
    pub two_sided: bool,
    /// Shown as it is, without light and shadow.
    pub unlit: bool,
    /// How much the colors painted on the model count, 0 to 1.
    pub paint: f32,
}

pub fn read(bytes: &[u8]) -> Result<Material, String> {
    let resource = Resource::parse(bytes)?;
    Ok(from_data(&kv3::read(&resource.block("DATA").ok_or("the material has no DATA block")?.data)?))
}

/// Settings come in lists of name and value. Newer materials end the names
/// of most settings with the number of the layer, `g_vColorTint1`.
fn find<'a>(data: &'a Node, list: &str, value: &str, names: &[&str]) -> Option<&'a Node> {
    names
        .iter()
        .find_map(|name| data.at(list).list().iter().find(|e| e.at("m_name").text().eq_ignore_ascii_case(name)))
        .map(|e| e.at(value))
}

fn from_data(data: &Node) -> Material {
    let texture = |names: &[&str]| find(data, "m_textureParams", "m_pValue", names).map(|v| v.text().replace('\\', "/").to_ascii_lowercase()).unwrap_or_default();
    let number = |names: &[&str]| find(data, "m_floatParams", "m_flValue", names).and_then(Node::number).filter(|v| v.is_finite()).map(|v| v as f32);
    let flag = |name: &str| find(data, "m_intParams", "m_nValue", &[name]).and_then(Node::number).is_some_and(|v| v != 0.0);
    let color = |names: &[&str], default: f32| {
        let list = find(data, "m_vectorParams", "m_value", names).map(Node::list).unwrap_or_default();
        std::array::from_fn(|i| list.get(i).and_then(Node::number).filter(|v| v.is_finite()).map_or(default, |v| v as f32))
    };
    // Some settings change while the game runs; their formula is not worked out here.
    let changing = |name: &str| data.at("m_dynamicParams").list().iter().any(|e| e.at("m_name").text() == name);

    let mut picture = texture(&["g_tColor", "g_tColor1", "g_tColorA", "g_tBaseColor"]);
    if picture.is_empty() {
        let other = data.at("m_textureParams").list().iter().find(|e| e.at("m_name").text().to_ascii_lowercase().contains("color"));
        picture = other.map(|e| e.at("m_pValue").text().replace('\\', "/").to_ascii_lowercase()).unwrap_or_default();
    }
    let cut = flag("F_ALPHA_TEST").then(|| number(&["g_flAlphaTestReference1", "g_flAlphaTestReference"]).unwrap_or(0.5));
    let glows = flag("F_SELF_ILLUM");
    let blend = match () {
        _ if flag("F_ADDITIVE_BLEND") || flag("F_ADDITIVE") => Blend::Add,
        _ if flag("F_TRANSLUCENT") => Blend::Mix,
        // Bodies of goo are glass as well, with a picture of where; those stay
        // solid, so that their colors can be seen and picked.
        _ if flag("F_GLASS") && texture(&["g_tGlass"]).starts_with("materials/default/") => Blend::Glass,
        _ => Blend::Solid,
    };
    Material {
        color: picture,
        normal: texture(&["g_tNormalRoughness", "g_tNormal", "g_tNormalRoughness1"]),
        occlusion: texture(&["g_tAmbientOcclusion"]),
        glow: if glows { texture(&["g_tSelfIllumMask"]) } else { String::new() },
        tint_mask: if flag("g_bMaskColorTint1") { texture(&["g_tTintMaskRimLightMask", "g_tTintMask"]) } else { String::new() },
        tint: color(&["g_vColorTint1", "g_vColorTint"], 1.0),
        adjust: color(&["g_vAlbedoContrastSaturationBrightness1"], 1.0),
        glow_tint: color(&["g_vSelfIllumTint1", "g_vSelfIllumTint"], 1.0),
        glow_scale: match number(&["g_flSelfIllumScale1", "g_flSelfIllumScale"]) {
            _ if !glows => 0.0,
            Some(scale) => scale,
            None => f32::from(u8::from(changing("g_flSelfIllumScale1"))),
        },
        glow_color: number(&["g_flSelfIllumAlbedoFactor1", "g_flSelfIllumAlbedoFactor"]).unwrap_or(1.0).clamp(0.0, 1.0),
        cut,
        blend,
        opacity: match blend {
            Blend::Glass => number(&["g_flCloakFactor1", "g_flCloakFactor"]),
            _ => number(&["g_flOpacityScale1", "g_flOpacityScale"]),
        }
        .unwrap_or(1.0)
        .clamp(0.0, 1.0),
        two_sided: flag("F_RENDER_BACKFACES"),
        unlit: flag("F_UNLIT"),
        paint: if flag("F_VERTEX_COLOR") || flag("F_PAINT_VERTEX_COLORS") { number(&["g_fVertexColorStrength1"]).unwrap_or(1.0).clamp(0.0, 1.0) } else { 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, key: &str, value: Node) -> Node {
        Node::Object(vec![("m_name".into(), Node::Text(name.into())), (key.into(), value)])
    }

    #[test]
    fn settings_are_found_with_and_without_the_layer_number() {
        let vector = |v: [f64; 4]| Node::List(v.iter().map(|x| Node::Float(*x)).collect());
        let data = Node::Object(vec![
            (
                "m_intParams".into(),
                Node::List(vec![
                    entry("F_ALPHA_TEST", "m_nValue", Node::Int(1)),
                    entry("F_SELF_ILLUM", "m_nValue", Node::Int(1)),
                    entry("F_RENDER_BACKFACES", "m_nValue", Node::Int(0)),
                    entry("g_bMaskColorTint1", "m_nValue", Node::Int(1)),
                ]),
            ),
            ("m_floatParams".into(), Node::List(vec![entry("g_flAlphaTestReference1", "m_flValue", Node::Float(0.25))])),
            (
                "m_vectorParams".into(),
                Node::List(vec![entry("g_vColorTint", "m_value", vector([0.5, 0.25, 1.0, 0.0])), entry("g_vAlbedoContrastSaturationBrightness1", "m_value", vector([1.0, 1.2, 1.5, 0.0]))]),
            ),
            (
                "m_textureParams".into(),
                Node::List(vec![
                    entry("g_tColor", "m_pValue", Node::Text("Models/Heroes\\Haze_Color.vtex".into())),
                    entry("g_tTintMask", "m_pValue", Node::Text("a/mask.vtex".into())),
                    entry("g_tSelfIllumMask", "m_pValue", Node::Text("a/glow.vtex".into())),
                ]),
            ),
            ("m_dynamicParams".into(), Node::List(vec![entry("g_flSelfIllumScale1", "m_value", Node::Blob(0))])),
        ]);
        let m = from_data(&data);
        assert_eq!((m.color.as_str(), m.tint_mask.as_str(), m.glow.as_str(), m.normal.as_str()), ("models/heroes/haze_color.vtex", "a/mask.vtex", "a/glow.vtex", ""));
        assert_eq!((m.tint, m.adjust), ([0.5, 0.25, 1.0], [1.0, 1.2, 1.5]));
        assert_eq!((m.cut, m.blend, m.opacity, m.two_sided, m.unlit), (Some(0.25), Blend::Solid, 1.0, false, false));
        // The glow changes while the game runs; it is shown at its full strength.
        assert_eq!((m.glow_scale, m.glow_color, m.paint), (1.0, 1.0, 0.0));
        // An empty material is a white one.
        let plain = from_data(&Node::Null);
        assert_eq!((plain.tint, plain.adjust, plain.glow_scale, plain.cut), ([1.0; 3], [1.0; 3], 0.0, None));
    }

    #[test]
    fn see_through_kinds() {
        let with = |name: &str| from_data(&Node::Object(vec![("m_intParams".into(), Node::List(vec![entry(name, "m_nValue", Node::Int(1)), entry("F_TRANSLUCENT", "m_nValue", Node::Int(1))]))]));
        assert_eq!(with("F_ADDITIVE_BLEND").blend, Blend::Add);
        assert_eq!(with("F_UNLIT").blend, Blend::Mix);
        assert!(with("F_UNLIT").unlit);
    }

    #[test]
    fn glass_lets_through_what_is_behind_it() {
        let with = |mask: &str| {
            from_data(&Node::Object(vec![
                ("m_intParams".into(), Node::List(vec![entry("F_GLASS", "m_nValue", Node::Int(1))])),
                ("m_floatParams".into(), Node::List(vec![entry("g_flCloakFactor1", "m_flValue", Node::Float(0.75)), entry("g_flOpacityScale1", "m_flValue", Node::Float(0.5))])),
                ("m_textureParams".into(), Node::List(vec![entry("g_tGlass", "m_pValue", Node::Text(mask.into()))])),
            ]))
        };
        let dome = with("materials/default/default_mask_tga_344101f8.vtex");
        assert_eq!((dome.blend, dome.opacity), (Blend::Glass, 0.75));
        // A body of goo with a picture of where it is goo is shown solid.
        let goo = with("models/goo/materials/goo_glass.vtex");
        assert_eq!((goo.blend, goo.opacity), (Blend::Solid, 0.5));
    }
}

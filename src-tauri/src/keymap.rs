//! What the keys type, in the format of VIA's own save file, which is what
//! `vial` writes the keymap it read out of the keyboard in.
//!
//! `layers[l][row * cols + col]` is VIA's flat order, and `encoders[e][l]` is
//! `[ccw, cw]`.

use serde::{Deserialize, Serialize};

use crate::layout::Layout;

#[derive(Debug, Clone, Serialize)]
pub struct Keymap {
    /// `layers[l][row * cols + col]`
    pub layers: Vec<Vec<String>>,
    /// `encoders[e][l] = [ccw, cw]`
    pub encoders: Vec<Vec<[String; 2]>>,
}

#[derive(Deserialize)]
struct ViaSave {
    layers: Vec<Vec<String>>,
    #[serde(default)]
    encoders: Vec<Vec<[String; 2]>>,
}

pub fn parse(text: &str, layout: &Layout) -> Result<Keymap, String> {
    let save: ViaSave = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if save.layers.is_empty() {
        return Err("no layers".into());
    }
    let cells = layout.rows * layout.cols;
    if let Some(bad) = save.layers.iter().position(|l| l.len() != cells) {
        return Err(format!("layer {bad} has {} cells, the matrix has {cells}", save.layers[bad].len()));
    }
    Ok(Keymap { layers: save.layers, encoders: save.encoders })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        crate::layout::parse(
            r#"{"vendorId":"0x1234","productId":"0x0001","matrix":{"rows":1,"cols":2},"layouts":{"keymap":[["0,0","0,1"]]}}"#,
        )
        .unwrap()
    }

    #[test]
    fn a_via_save_reads() {
        let km = parse(
            r#"{"name":"t","vendorProductId":305397761,"macros":[],"layers":[["KC_A","KC_B"],["KC_TRNS","KC_1"]],"encoders":[[["KC_VOLD","KC_VOLU"],["KC_TRNS","KC_TRNS"]]]}"#,
            &layout(),
        )
        .unwrap();
        assert_eq!(km.layers.len(), 2);
        assert_eq!(km.encoders[0][0], ["KC_VOLD".to_string(), "KC_VOLU".to_string()]);
    }

    #[test]
    fn a_layer_of_the_wrong_size_is_refused() {
        assert!(parse(r#"{"layers":[["KC_A"]]}"#, &layout()).unwrap_err().contains("the matrix has 2"));
    }
}

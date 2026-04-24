use crate::develop::params::DevelopParams;
use color_eyre::eyre::{Result, eyre};

pub const GENZO_XMP_NS: &str = "https://genzo.app/ns/1.0/";

pub fn build_xmp_packet(params: &DevelopParams) -> String {
    let tc = &params.tone_curve;
    let cc = &params.color_cast_curve;
    let lc = &params.lens_correction;
    format!(
        concat!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n",
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n",
            "  <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n",
            "    <rdf:Description rdf:about=\"\" xmlns:genzo=\"{ns}\" ",
            "genzo:Version=\"1\" genzo:Exposure=\"{exposure:.6}\" ",
            "genzo:HighlightRecovery=\"{highlight}\" ",
            "genzo:WhiteBalanceR=\"{wb_r:.6}\" genzo:WhiteBalanceG1=\"{wb_g1:.6}\" ",
            "genzo:WhiteBalanceB=\"{wb_b:.6}\" genzo:WhiteBalanceG2=\"{wb_g2:.6}\" ",
            "genzo:NoiseReduction=\"{noise}\" ",
            "genzo:Rotation=\"{rotation}\" ",
            "genzo:ToneCurveEnabled=\"{tc_enabled}\" ",
            "genzo:ToneCurveP0=\"{tc_p0:.6}\" genzo:ToneCurveP1=\"{tc_p1:.6}\" ",
            "genzo:ToneCurveP2=\"{tc_p2:.6}\" genzo:ToneCurveP3=\"{tc_p3:.6}\" ",
            "genzo:ToneCurveP4=\"{tc_p4:.6}\" ",
            "genzo:ColorCastCurveEnabled=\"{cc_enabled}\" ",
            "genzo:ColorCastHueP0=\"{cc_h0:.6}\" genzo:ColorCastHueP1=\"{cc_h1:.6}\" ",
            "genzo:ColorCastHueP2=\"{cc_h2:.6}\" genzo:ColorCastHueP3=\"{cc_h3:.6}\" ",
            "genzo:ColorCastHueP4=\"{cc_h4:.6}\" ",
            "genzo:ColorCastAmountP0=\"{cc_a0:.6}\" genzo:ColorCastAmountP1=\"{cc_a1:.6}\" ",
            "genzo:ColorCastAmountP2=\"{cc_a2:.6}\" genzo:ColorCastAmountP3=\"{cc_a3:.6}\" ",
            "genzo:ColorCastAmountP4=\"{cc_a4:.6}\" ",
            "genzo:ColorCastSaturationP0=\"{cc_s0:.6}\" genzo:ColorCastSaturationP1=\"{cc_s1:.6}\" ",
            "genzo:ColorCastSaturationP2=\"{cc_s2:.6}\" genzo:ColorCastSaturationP3=\"{cc_s3:.6}\" ",
            "genzo:ColorCastSaturationP4=\"{cc_s4:.6}\" ",
            "genzo:LensCorrEnabled=\"{lc_enabled}\" ",
            "genzo:LensCorrK0=\"{lc_k0:.8}\" genzo:LensCorrK1=\"{lc_k1:.8}\" ",
            "genzo:LensCorrK2=\"{lc_k2:.8}\" genzo:LensCorrK3=\"{lc_k3:.8}\" ",
            "genzo:LensCorrCx=\"{lc_cx:.8}\" genzo:LensCorrCy=\"{lc_cy:.8}\" />\n",
            "  </rdf:RDF>\n",
            "</x:xmpmeta>\n",
            "<?xpacket end=\"w\"?>"
        ),
        ns = GENZO_XMP_NS,
        exposure = params.exposure,
        highlight = params.highlight_recovery,
        wb_r = params.white_balance.r,
        wb_g1 = params.white_balance.g1,
        wb_b = params.white_balance.b,
        wb_g2 = params.white_balance.g2,
        noise = params.noise_reduction,
        rotation = params.rotation,
        tc_enabled = tc.enabled,
        tc_p0 = tc.points[0],
        tc_p1 = tc.points[1],
        tc_p2 = tc.points[2],
        tc_p3 = tc.points[3],
        tc_p4 = tc.points[4],
        cc_enabled = cc.enabled,
        cc_h0 = cc.hue_degrees[0],
        cc_h1 = cc.hue_degrees[1],
        cc_h2 = cc.hue_degrees[2],
        cc_h3 = cc.hue_degrees[3],
        cc_h4 = cc.hue_degrees[4],
        cc_a0 = cc.amount[0],
        cc_a1 = cc.amount[1],
        cc_a2 = cc.amount[2],
        cc_a3 = cc.amount[3],
        cc_a4 = cc.amount[4],
        cc_s0 = cc.saturation[0],
        cc_s1 = cc.saturation[1],
        cc_s2 = cc.saturation[2],
        cc_s3 = cc.saturation[3],
        cc_s4 = cc.saturation[4],
        lc_enabled = lc.enabled,
        lc_k0 = lc.k0,
        lc_k1 = lc.k1,
        lc_k2 = lc.k2,
        lc_k3 = lc.k3,
        lc_cx = lc.cx,
        lc_cy = lc.cy,
    )
}

pub fn parse_xmp_packet(xml: &str) -> Result<Option<DevelopParams>> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|err| eyre!("failed to parse XMP packet: {}", err))?;

    for node in doc.descendants().filter(|node| {
        node.has_tag_name((
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#",
            "Description",
        ))
    }) {
        if node.attribute((GENZO_XMP_NS, "Version")).is_none()
            && node.attribute((GENZO_XMP_NS, "Exposure")).is_none()
        {
            continue;
        }

        let mut params = DevelopParams::default();
        if let Some(value) = node.attribute((GENZO_XMP_NS, "Exposure")) {
            params.exposure = parse_attr(value, "Exposure")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "HighlightRecovery")) {
            params.highlight_recovery = parse_attr(value, "HighlightRecovery")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "WhiteBalanceR")) {
            params.white_balance.r = parse_attr(value, "WhiteBalanceR")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "WhiteBalanceG1")) {
            params.white_balance.g1 = parse_attr(value, "WhiteBalanceG1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "WhiteBalanceB")) {
            params.white_balance.b = parse_attr(value, "WhiteBalanceB")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "WhiteBalanceG2")) {
            params.white_balance.g2 = parse_attr(value, "WhiteBalanceG2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "NoiseReduction")) {
            params.noise_reduction = parse_attr(value, "NoiseReduction")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "Rotation")) {
            params.rotation = parse_attr(value, "Rotation")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveEnabled")) {
            params.tone_curve.enabled = parse_attr(value, "ToneCurveEnabled")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveP0")) {
            params.tone_curve.points[0] = parse_attr(value, "ToneCurveP0")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveP1")) {
            params.tone_curve.points[1] = parse_attr(value, "ToneCurveP1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveP2")) {
            params.tone_curve.points[2] = parse_attr(value, "ToneCurveP2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveP3")) {
            params.tone_curve.points[3] = parse_attr(value, "ToneCurveP3")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ToneCurveP4")) {
            params.tone_curve.points[4] = parse_attr(value, "ToneCurveP4")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastCurveEnabled")) {
            params.color_cast_curve.enabled = parse_attr(value, "ColorCastCurveEnabled")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastHueP0")) {
            params.color_cast_curve.hue_degrees[0] = parse_attr(value, "ColorCastHueP0")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastHueP1")) {
            params.color_cast_curve.hue_degrees[1] = parse_attr(value, "ColorCastHueP1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastHueP2")) {
            params.color_cast_curve.hue_degrees[2] = parse_attr(value, "ColorCastHueP2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastHueP3")) {
            params.color_cast_curve.hue_degrees[3] = parse_attr(value, "ColorCastHueP3")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastHueP4")) {
            params.color_cast_curve.hue_degrees[4] = parse_attr(value, "ColorCastHueP4")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastAmountP0")) {
            params.color_cast_curve.amount[0] = parse_attr(value, "ColorCastAmountP0")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastAmountP1")) {
            params.color_cast_curve.amount[1] = parse_attr(value, "ColorCastAmountP1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastAmountP2")) {
            params.color_cast_curve.amount[2] = parse_attr(value, "ColorCastAmountP2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastAmountP3")) {
            params.color_cast_curve.amount[3] = parse_attr(value, "ColorCastAmountP3")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastAmountP4")) {
            params.color_cast_curve.amount[4] = parse_attr(value, "ColorCastAmountP4")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastSaturationP0")) {
            params.color_cast_curve.saturation[0] = parse_attr(value, "ColorCastSaturationP0")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastSaturationP1")) {
            params.color_cast_curve.saturation[1] = parse_attr(value, "ColorCastSaturationP1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastSaturationP2")) {
            params.color_cast_curve.saturation[2] = parse_attr(value, "ColorCastSaturationP2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastSaturationP3")) {
            params.color_cast_curve.saturation[3] = parse_attr(value, "ColorCastSaturationP3")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "ColorCastSaturationP4")) {
            params.color_cast_curve.saturation[4] = parse_attr(value, "ColorCastSaturationP4")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrEnabled")) {
            params.lens_correction.enabled = parse_attr(value, "LensCorrEnabled")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrK0")) {
            params.lens_correction.k0 = parse_attr(value, "LensCorrK0")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrK1")) {
            params.lens_correction.k1 = parse_attr(value, "LensCorrK1")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrK2")) {
            params.lens_correction.k2 = parse_attr(value, "LensCorrK2")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrK3")) {
            params.lens_correction.k3 = parse_attr(value, "LensCorrK3")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrCx")) {
            params.lens_correction.cx = parse_attr(value, "LensCorrCx")?;
        }
        if let Some(value) = node.attribute((GENZO_XMP_NS, "LensCorrCy")) {
            params.lens_correction.cy = parse_attr(value, "LensCorrCy")?;
        }
        params.clamp_in_place();
        return Ok(Some(params));
    }

    Ok(None)
}

fn parse_attr<T>(value: &str, name: &str) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    value
        .parse::<T>()
        .map_err(|err| eyre!("invalid XMP attribute {}: {}", name, err))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::params::WhiteBalance;

    #[test]
    fn build_and_parse_round_trip() {
        let params = DevelopParams {
            exposure: 0.7,
            highlight_recovery: 3,
            white_balance: WhiteBalance {
                r: 2.46,
                g1: 1.0,
                b: 1.74,
                g2: 1.0,
            },
            noise_reduction: 50,
            rotation: 1,
            tone_curve: Default::default(),
            color_cast_curve: Default::default(),
            lens_correction: crate::develop::params::LensCorrection {
                enabled: true,
                k0: 0.01,
                k1: -0.02,
                k2: 0.0,
                k3: 0.0,
                cx: -0.1,
                cy: 0.2,
            },
        };

        let packet = build_xmp_packet(&params);
        let decoded = parse_xmp_packet(&packet)
            .expect("parse should succeed")
            .expect("packet should contain genzo params");

        assert_eq!(decoded, params);
    }

    #[test]
    fn tone_curve_round_trip() {
        use crate::develop::params::ToneCurve;
        let params = DevelopParams {
            tone_curve: ToneCurve {
                points: [0.0, 0.18, 0.52, 0.85, 1.0],
                enabled: true,
            },
            ..DevelopParams::default()
        };

        let packet = build_xmp_packet(&params);
        let decoded = parse_xmp_packet(&packet)
            .expect("parse should succeed")
            .expect("packet should contain genzo params");

        assert_eq!(decoded.tone_curve.enabled, true);
        assert!((decoded.tone_curve.points[0] - 0.0).abs() < 1e-5);
        assert!((decoded.tone_curve.points[1] - 0.18).abs() < 1e-5);
        assert!((decoded.tone_curve.points[2] - 0.52).abs() < 1e-5);
        assert!((decoded.tone_curve.points[3] - 0.85).abs() < 1e-5);
        assert!((decoded.tone_curve.points[4] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn color_cast_curve_round_trip() {
        use crate::develop::params::ColorCastCurve;
        let params = DevelopParams {
            color_cast_curve: ColorCastCurve {
                hue_degrees: [190.0, 180.0, 170.0, 40.0, 30.0],
                amount: [0.4, 0.3, 0.2, 0.1, 0.2],
                saturation: [0.5, 0.4, 0.3, 0.2, 0.1],
                enabled: true,
            },
            ..DevelopParams::default()
        };

        let packet = build_xmp_packet(&params);
        let decoded = parse_xmp_packet(&packet)
            .expect("parse should succeed")
            .expect("packet should contain genzo params");

        assert!(decoded.color_cast_curve.enabled);
        assert!((decoded.color_cast_curve.hue_degrees[0] - 190.0).abs() < 1e-5);
        assert!((decoded.color_cast_curve.hue_degrees[1] - 180.0).abs() < 1e-5);
        assert!((decoded.color_cast_curve.hue_degrees[2] - 170.0).abs() < 1e-5);
        assert!((decoded.color_cast_curve.hue_degrees[3] - 40.0).abs() < 1e-5);
        assert!((decoded.color_cast_curve.hue_degrees[4] - 30.0).abs() < 1e-5);
        assert!((decoded.color_cast_curve.amount[0] - 0.4).abs() < 1e-5);
        assert!((decoded.color_cast_curve.amount[1] - 0.3).abs() < 1e-5);
        assert!((decoded.color_cast_curve.amount[2] - 0.2).abs() < 1e-5);
        assert!((decoded.color_cast_curve.amount[3] - 0.1).abs() < 1e-5);
        assert!((decoded.color_cast_curve.amount[4] - 0.2).abs() < 1e-5);
        assert!((decoded.color_cast_curve.saturation[0] - 0.5).abs() < 1e-5);
        assert!((decoded.color_cast_curve.saturation[1] - 0.4).abs() < 1e-5);
        assert!((decoded.color_cast_curve.saturation[2] - 0.3).abs() < 1e-5);
        assert!((decoded.color_cast_curve.saturation[3] - 0.2).abs() < 1e-5);
        assert!((decoded.color_cast_curve.saturation[4] - 0.1).abs() < 1e-5);
    }

    #[test]
    fn parse_returns_none_for_non_genzo_xmp() {
        let packet = concat!(
            "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
            "<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">",
            "<rdf:Description rdf:about=\"\" />",
            "</rdf:RDF></x:xmpmeta>"
        );

        assert!(parse_xmp_packet(packet).unwrap().is_none());
    }
}
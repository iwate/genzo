use crate::develop::params::DevelopParams;
use color_eyre::eyre::{Result, eyre};

pub const GENZO_XMP_NS: &str = "https://genzo.app/ns/1.0/";

pub fn build_xmp_packet(params: &DevelopParams) -> String {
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
            "genzo:NoiseReduction=\"{noise}\" />\n",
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
            tone_curve: Default::default(),
        };

        let packet = build_xmp_packet(&params);
        let decoded = parse_xmp_packet(&packet)
            .expect("parse should succeed")
            .expect("packet should contain genzo params");

        assert_eq!(decoded, params);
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
use crate::{
    document_to_cdxml, parse_cdxml_document, ChemSemaDocument, InterchangeDocument,
    InterchangeObject, InterchangeProperty,
};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::OnceLock;

mod decode;
mod encode;
mod enums;
mod interchange;
mod schema;
mod text_tables;
mod utils;

use decode::*;
use encode::*;
use enums::*;
use interchange::*;
use schema::*;
use text_tables::*;
use utils::*;

pub(crate) use interchange::decode_hex_bytes;

const CDX_HEADER: &[u8; 22] = b"VjCD0100\x04\x03\x02\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00";
const CDX_COORD_FACTOR: f64 = 65_536.0;

pub fn parse_cdx_document(bytes: &[u8], title: Option<&str>) -> Result<ChemSemaDocument, String> {
    let tree = CdxReader::new(bytes).read()?;
    let cdxml = CdxmlWriter::new().write(&tree);
    let interchange = interchange_object_from_cdx(&tree);
    let mut document = parse_cdxml_document(&cdxml, title)?;
    document.interchange.insert(
        "cdx".to_string(),
        InterchangeDocument {
            format: "cdx".to_string(),
            version: Some("0100".to_string()),
            root: interchange,
        },
    );
    document.document.meta["sourceFormat"] = json!("cdx");
    if let Some(import) = document.document.meta.get_mut("import") {
        import["cdx"] = json!({ "nativeImport": true });
    }
    Ok(document)
}

pub fn document_to_cdx(document: &ChemSemaDocument) -> Result<Vec<u8>, String> {
    validate_cdx_chemical_property_types(document)?;
    if document
        .scene_objects()
        .into_iter()
        .any(|object| object.object_type == "stoichiometry-grid")
    {
        return Err(
            "CDX has no verified StoichiometryGrid object or property tags; save as CCJS or CDXML"
                .to_string(),
        );
    }
    let cdxml = document_to_cdxml(document);
    let mut root = crate::cdxml::parse_xml_tree(&cdxml)?;
    normalize_compressed_embedded_payloads_for_cdx(&mut root)?;
    // Binary passthrough must obey the same graph membership as the XML
    // projection, including after undo/redo. Keep the original for history.
    let mut binary_source = document.interchange.get("cdx").map(|s| s.root.clone());
    if let Some(root) = binary_source.as_mut() {
        crate::cdxml::retain_live_fragment_sources(root, document);
    }
    let source = binary_source.as_ref();
    if let Some(source) = source {
        overlay_unmodeled_cdx_values(&mut root, source);
    }
    let mut writer = CdxWriter::new(source);
    if let Some(source) = source.filter(|_| document.scene_objects().iter().any(|o| o.payload.table.is_some())) {
        writer.moved = moved_page_sources(source, &root);
    }
    writer.write(&root)
}

fn normalize_compressed_embedded_payloads_for_cdx(
    node: &mut crate::cdxml::XmlNode,
) -> Result<(), String> {
    if node.name == "embeddedobject" {
        for (compressed, plain, size_attribute) in [
            (
                "CompressedEnhancedMetafile",
                "EnhancedMetafile",
                "UncompressedEnhancedMetafileSize",
            ),
            (
                "CompressedWindowsMetafile",
                "WindowsMetafile",
                "UncompressedWindowsMetafileSize",
            ),
            (
                "CompressedOLEObject",
                "OLEObject",
                "UncompressedOLEObjectSize",
            ),
        ] {
            let Some(encoded) = node.attrs.get(compressed).cloned() else {
                continue;
            };
            let compact = encoded
                .bytes()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect::<Vec<_>>();
            let compressed_bytes = BASE64
                .decode(compact)
                .map_err(|error| format!("{compressed}: invalid base64: {error}"))?;
            let expected_size = node
                .attrs
                .get(size_attribute)
                .and_then(|value| value.parse::<u64>().ok());
            let (decoded_format, decoded, _) = crate::embedded_preview::decompress_container(
                compressed,
                &compressed_bytes,
                expected_size,
            )
            .map_err(|result| {
                format!(
                    "{compressed}: {}",
                    result
                        .detail
                        .unwrap_or_else(|| "compressed payload decode failed".to_string())
                )
            })?;
            if decoded_format != plain {
                return Err(format!(
                    "{compressed}: decoded format {decoded_format} does not match {plain}"
                ));
            }
            node.attrs.remove(compressed);
            node.attrs.remove(size_attribute);
            node.attrs
                .insert(plain.to_string(), encode_hex_bytes(&decoded));
        }
    }
    for child in &mut node.children {
        normalize_compressed_embedded_payloads_for_cdx(child)?;
    }
    Ok(())
}

fn validate_cdx_chemical_property_types(document: &ChemSemaDocument) -> Result<(), String> {
    for property in &document.chemical_properties {
        if property.property_type.code.is_none() && property.property_type.name.is_some() {
            return Err(format!(
                "chemical property '{}' has a CDXML-only named custom type; CDX requires a numeric custom type code greater than 0x8000",
                property.id
            ));
        }
    }
    Ok(())
}

pub fn cdx_to_cdxml(bytes: &[u8]) -> Result<String, String> {
    let tree = CdxReader::new(bytes).read()?;
    Ok(CdxmlWriter::new().write(&tree))
}

pub fn cdxml_to_cdx(cdxml: &str) -> Result<Vec<u8>, String> {
    let root = crate::cdxml::parse_xml_tree(cdxml)?;
    CdxWriter::new(None).write(&root)
}

#[derive(Debug, Clone)]
struct CdxNode {
    name: String,
    tag: u16,
    id: u32,
    attrs: BTreeMap<String, String>,
    properties: Vec<CdxRawProperty>,
    text_runs: Vec<CdxTextRun>,
    text: Option<String>,
    children: Vec<CdxNode>,
}

#[derive(Debug, Clone)]
struct CdxRawProperty {
    tag: u16,
    data: Vec<u8>,
}

#[derive(Debug, Clone)]
struct CdxTextRun {
    start: usize,
    font: u16,
    face: u16,
    size: f64,
    color: u16,
}

// ChemDraw 22.2 writes plate ranges and band values as integers. Restrict
// these mappings to their owners so other drawing objects keep their codecs.
fn decode_plate_property(
    owner: &str,
    tag: u16,
    data: &[u8],
) -> Result<Option<(&'static str, String)>, String> {
    let invalid = || {
        format!(
            "invalid CDX {owner} property {tag:#06x} ({} bytes)",
            data.len()
        )
    };
    let int = || -> Result<i32, String> {
        Ok(i32::from_le_bytes(data.try_into().map_err(|_| invalid())?))
    };
    let short = || -> Result<u16, String> {
        Ok(u16::from_le_bytes(data.try_into().map_err(|_| invalid())?))
    };
    let implied = || -> Result<String, String> {
        if !data.is_empty() {
            return Err(invalid());
        }
        Ok("yes".to_string())
    };
    Ok(Some(match (owner, tag) {
        ("gepplate", 0x0AA4) => ("ShowBorders", implied()?),
        ("gepplate", 0x0AB3) => ("ShowScale", implied()?),
        ("gepplate", 0x0AB4) => ("UnitID", int()?.to_string()),
        ("gepplate", 0x0AB5) => ("StartRange", int()?.to_string()),
        ("gepplate", 0x0AB6) => ("EndRange", int()?.to_string()),
        ("gepplate", 0x0ABA) => {
            let width = f64::from_le_bytes(data.try_into().map_err(|_| invalid())?);
            if !width.is_finite() {
                return Err(invalid());
            }
            ("AxisWidth", width.to_string())
        }
        ("gepband", 0x0812 | 0x0813) => {
            let name = if tag == 0x0812 { "Width" } else { "Height" };
            (name, (f64::from(int()?) / CDX_COORD_FACTOR).to_string())
        }
        ("gepband", 0x0AB7) => ("ShowValue", implied()?),
        ("gepband", 0x0AB8) => ("BandValue", int()?.to_string()),
        ("gepband", 0x0A08) => ("CurveType", short()?.to_string()),
        ("gepplate" | "gepband" | "tlcplate" | "tlcspot", 0x0306) => {
            // Avoid interpreting one 16-bit opacity step as fully opaque.
            ("alpha", (f64::from(short()?) / 65535.0).to_string())
        }
        _ => return Ok(None),
    }))
}

fn decode_plasmid_property(
    object_name: &str,
    tag: u16,
    data: &[u8],
) -> Option<(&'static str, String)> {
    let name = match (object_name, tag) {
        ("plasmidmap", 0x1300) => "NumberBasePairs",
        ("plasmidmap", 0x1307) => "RingRadius",
        ("plasmidregion", 0x1304) => "RegionStart",
        ("plasmidregion", 0x1305) => "RegionEnd",
        ("plasmidregion", 0x1306) => "RegionOffset",
        ("plasmidmarker", 0x1302) => "MarkerOffset",
        ("plasmidmarker", 0x1303) => "MarkerAngle",
        ("plasmidmarker", 0x0D05) => "Value",
        _ => return None,
    };
    let bytes: [u8; 4] = data.try_into().ok()?;
    Some((name, i32::from_le_bytes(bytes).to_string()))
}

fn encode_plasmid_property(
    object_name: &str,
    property_name: &str,
    value: &str,
) -> Option<(u16, Vec<u8>)> {
    let tag = match (object_name, property_name) {
        ("plasmidmap", "NumberBasePairs") => 0x1300,
        ("plasmidmap", "RingRadius") => 0x1307,
        ("plasmidregion", "RegionStart") => 0x1304,
        ("plasmidregion", "RegionEnd") => 0x1305,
        ("plasmidregion", "RegionOffset") => 0x1306,
        ("plasmidmarker", "MarkerOffset") => 0x1302,
        ("plasmidmarker", "MarkerAngle") => 0x1303,
        ("plasmidmarker", "Value") => 0x0D05,
        _ => return None,
    };
    let numeric = value.parse::<i32>().ok()?;
    Some((tag, numeric.to_le_bytes().to_vec()))
}

// ObjectTag_Value is polymorphic. Plasmid markers reuse its tag for an
// integer coordinate, so only apply this codec to objecttag children.
fn decode_object_tag_value(kind: Option<&str>, data: &[u8]) -> Result<Option<String>, String> {
    let value = match crate::ObjectTagType::from_cdxml(kind) {
        crate::ObjectTagType::Long => i32::from_le_bytes(
            data.try_into()
                .map_err(|_| "invalid CDX Long object tag length")?,
        )
        .to_string(),
        crate::ObjectTagType::Double => {
            let v = f64::from_le_bytes(
                data.try_into()
                    .map_err(|_| "invalid CDX Double object tag length")?,
            );
            if !v.is_finite() {
                return Err("non-finite CDX Double object tag".into());
            }
            v.to_string()
        }
        crate::ObjectTagType::String => {
            // Unformatted bytes, without a CDXString style table. Leave
            // unfamiliar encodings in the raw interchange record.
            let Ok(text) = std::str::from_utf8(data) else {
                return Ok(None);
            };
            if text
                .chars()
                .any(|c| c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
            {
                return Ok(None);
            }
            text.to_owned()
        }
        crate::ObjectTagType::Unknown => return Ok(None),
    };
    Ok(Some(value))
}

fn encode_object_tag_value(kind: Option<&str>, value: &str) -> Result<Vec<u8>, String> {
    match crate::ObjectTagType::from_cdxml(kind) {
        crate::ObjectTagType::Long => Ok(value
            .parse::<i32>()
            .map_err(|_| "invalid CDX Long object tag")?
            .to_le_bytes()
            .to_vec()),
        crate::ObjectTagType::Double => {
            let v = value
                .parse::<f64>()
                .map_err(|_| "invalid CDX Double object tag")?;
            if !v.is_finite() {
                return Err("non-finite CDX Double object tag".into());
            }
            Ok(v.to_le_bytes().to_vec())
        }
        crate::ObjectTagType::String | crate::ObjectTagType::Unknown => {
            Ok(value.as_bytes().to_vec())
        }
    }
}

struct CdxReader<'a> {
    bytes: &'a [u8],
    offset: usize,
    font_table: Option<FontTable>,
    legacy_chemsema_object_tags: bool,
}

impl<'a> CdxReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            offset: 0,
            font_table: None,
            // ChemDraw 12 and ChemDraw 21 both write the long-established
            // 0x801B..0x802B object registry (Arrow=0x8021).  A previous
            // ChemSema beta followed the shifted static SDK table instead;
            // its explicit marker is handled as a compatibility dialect.
            legacy_chemsema_object_tags: true,
        }
    }

    fn read(mut self) -> Result<CdxNode, String> {
        if self.bytes.len() < CDX_HEADER.len() || &self.bytes[..CDX_HEADER.len()] != CDX_HEADER {
            return Err("invalid CDX header".to_string());
        }
        self.offset = CDX_HEADER.len();
        let root = self.read_object()?;
        self.consume_file_end_marker();
        Ok(root)
    }

    fn read_object(&mut self) -> Result<CdxNode, String> {
        let tag = self.read_u16()?;
        let id = self.read_u32()?;
        let name = if self.legacy_chemsema_object_tags {
            legacy_chemsema_object_name(tag).or_else(|| object_name(tag))
        } else {
            object_name(tag)
        }
        .unwrap_or("unknown")
        .to_string();
        let mut node = CdxNode {
            name,
            tag,
            id,
            attrs: BTreeMap::new(),
            properties: Vec::new(),
            text_runs: Vec::new(),
            text: None,
            children: Vec::new(),
        };
        node.attrs.insert("id".to_string(), id.to_string());

        loop {
            let tag = self.read_u16()?;
            if tag == 0 {
                break;
            }
            if is_object_tag(tag) {
                self.offset -= 2;
                node.children.push(self.read_object()?);
                continue;
            }
            let len = self.read_property_len()?;
            let data = self.read_bytes(len)?;
            node.properties.push(CdxRawProperty {
                tag,
                data: data.to_vec(),
            });
            self.apply_property(&mut node, tag, data)?;
        }
        // Read after the complete property list: Value can precede TagType.
        if node.name == "objecttag" {
            if let Some(raw) = node.properties.iter().rev().find(|p| p.tag == 0x0D05) {
                if let Some(value) = decode_object_tag_value(
                    node.attrs.get("TagType").map(String::as_str),
                    &raw.data,
                )? {
                    node.attrs.insert("Value".into(), value);
                }
            }
        }
        // UTF8Text is itself a styled CDXString, with its own byte offsets.
        // ChemDraw uses it in preference to the platform-encoded Text mirror.
        // Resolve after all properties so file order cannot change the result.
        if node.name == "t" {
            if let Some(property) = node.properties.iter().rev().find(|p| p.tag == 0x0709) {
                let unicode = parse_cdx_string(&property.data, None);
                node.text = Some(unicode.text);
                if !unicode.runs.is_empty() {
                    node.text_runs = unicode.runs;
                }
            }
        }
        Ok(node)
    }

    fn apply_property(&mut self, node: &mut CdxNode, tag: u16, data: &[u8]) -> Result<(), String> {
        if node.name == "objecttag" && tag == 0x0D05 {
            return Ok(());
        }
        if let Some((name, value)) = decode_plate_property(&node.name, tag, data)? {
            node.attrs.insert(name.to_string(), value);
            return Ok(());
        }
        if let Some((name, value)) = decode_plasmid_property(&node.name, tag, data) {
            node.attrs.insert(name.to_string(), value);
            return Ok(());
        }
        if node.name == "spectrum" && tag == 0x0A86 {
            if data.is_empty() || !data.len().is_multiple_of(8) {
                return Err(format!(
                    "invalid CDX Spectrum_DataPoint payload length {}",
                    data.len()
                ));
            }
            let text = node.text.get_or_insert_with(String::new);
            for chunk in data.chunks_exact(8) {
                let value = f64::from_le_bytes(
                    chunk
                        .try_into()
                        .expect("chunks_exact(8) yields eight-byte slices"),
                );
                if !value.is_finite() {
                    return Err("CDX Spectrum_DataPoint contains a non-finite value".to_string());
                }
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&fmt_num(value));
            }
            return Ok(());
        }
        if tag == 0x0100 {
            if let Some(table) = parse_font_table(data) {
                self.font_table = Some(table.clone());
                node.children.push(table.into_node());
            }
            return Ok(());
        }
        if tag == 0x0300 {
            if let Some(table) = parse_color_table(data) {
                node.children.push(table.into_node());
            }
            return Ok(());
        }
        if tag == 0x0700 {
            let text = parse_cdx_string(data, self.font_table.as_ref());
            node.text = Some(text.text);
            node.text_runs = text.runs;
            return Ok(());
        }
        if tag == 0x000E {
            if let Some(value) = decode_represents_property(data) {
                let mut parts = value.split_whitespace();
                if let (Some(object), Some(property_tag)) = (parts.next(), parts.next()) {
                    let attribute = parse_hex_u16(property_tag)
                        .and_then(official_property_info)
                        .map(|(name, _)| name)
                        .unwrap_or_else(|| property_tag.to_string());
                    let mut attrs = BTreeMap::new();
                    attrs.insert("object".to_string(), object.to_string());
                    attrs.insert("attribute".to_string(), attribute);
                    node.children.push(CdxNode {
                        name: "represent".to_string(),
                        tag,
                        id: 0,
                        attrs,
                        properties: Vec::new(),
                        text_runs: Vec::new(),
                        text: None,
                        children: Vec::new(),
                    });
                }
            }
            return Ok(());
        }
        if tag == 0x080A || tag == 0x080B {
            if let Some((font, face, size, color)) = decode_font_style(data) {
                let prefix = if tag == 0x080A { "Label" } else { "Caption" };
                if font != u16::MAX {
                    node.attrs.insert(format!("{prefix}Font"), font.to_string());
                }
                if face != u16::MAX {
                    node.attrs.insert(format!("{prefix}Face"), face.to_string());
                }
                if size != u16::MAX as f64 / 20.0 {
                    node.attrs.insert(format!("{prefix}Size"), fmt_num(size));
                }
                if color != u16::MAX {
                    node.attrs
                        .insert(format!("{prefix}Color"), color.to_string());
                }
            }
            return Ok(());
        }
        if let Some((name, value)) = decode_property(tag, data, self.font_table.as_ref()) {
            if tag == 0x0003 && value.trim() == "ChemSema" {
                self.legacy_chemsema_object_tags = true;
            }
            if tag == 0x0006
                && value.starts_with("ChemSema/")
                && value.contains("cdx-tags=official")
            {
                self.legacy_chemsema_object_tags = false;
            }
            if tag == 0x0006 && value.contains("cdx-tags=chemdraw") {
                self.legacy_chemsema_object_tags = true;
            }
            node.attrs.insert(name.to_string(), value);
        } else if let Some((name, cdx_type)) = official_property_info(tag) {
            if let Some(value) = decode_official_lexical(&cdx_type, data) {
                node.attrs.insert(name, value);
            }
        }
        Ok(())
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        let bytes = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        let bytes = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_property_len(&mut self) -> Result<usize, String> {
        let short = self.read_u16()?;
        if short == 0xFFFF {
            Ok(self.read_u32()? as usize)
        } else {
            Ok(short as usize)
        }
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        if self.offset + len > self.bytes.len() {
            return Err("unexpected end of CDX stream".to_string());
        }
        let start = self.offset;
        self.offset += len;
        Ok(&self.bytes[start..start + len])
    }

    fn consume_file_end_marker(&mut self) {
        if self.offset + 2 <= self.bytes.len() {
            let marker = u16::from_le_bytes([self.bytes[self.offset], self.bytes[self.offset + 1]]);
            if marker == 0 {
                self.offset += 2;
            }
        }
    }
}

struct CdxmlWriter;

impl CdxmlWriter {
    fn new() -> Self {
        Self
    }

    fn write(&self, root: &CdxNode) -> String {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n");
        out.push_str("<!DOCTYPE CDXML SYSTEM \"http://www.cambridgesoft.com/xml/cdxml.dtd\" >\n");
        self.write_node(&mut out, root, 0);
        out
    }

    fn write_node(&self, out: &mut String, node: &CdxNode, indent: usize) {
        let tag_name = node.name.as_str();
        if tag_name == "fonttable" || tag_name == "colortable" {
            self.write_table_node(out, node, indent);
            return;
        }
        self.write_indent(out, indent);
        write!(out, "<{tag_name}").expect("write CDXML node");
        let mut attrs: Vec<_> = node.attrs.iter().collect();
        attrs.sort_by(|a, b| {
            attr_order(a.0)
                .cmp(&attr_order(b.0))
                .then_with(|| a.0.cmp(b.0))
        });
        for (key, value) in attrs {
            if key.starts_with("CDXRaw") {
                continue;
            }
            write!(out, " {key}=\"{}\"", escape_attr(value)).expect("write CDXML attr");
        }
        if node.children.is_empty() && node.text.is_none() {
            out.push_str("/>\n");
            return;
        }
        out.push_str(">\n");
        if let Some(text) = &node.text {
            self.write_text_runs(out, text, &node.text_runs, indent + 2);
        }
        for child in &node.children {
            self.write_node(out, child, indent + 2);
        }
        self.write_indent(out, indent);
        writeln!(out, "</{tag_name}>").expect("write CDXML node close");
    }

    fn write_table_node(&self, out: &mut String, node: &CdxNode, indent: usize) {
        self.write_indent(out, indent);
        writeln!(out, "<{}>", node.name).expect("write table open");
        for child in &node.children {
            self.write_node(out, child, indent + 2);
        }
        self.write_indent(out, indent);
        writeln!(out, "</{}>", node.name).expect("write table close");
    }

    fn write_text_runs(&self, out: &mut String, text: &str, runs: &[CdxTextRun], indent: usize) {
        if runs.is_empty() {
            self.write_indent(out, indent);
            writeln!(out, "{}", escape_text(text)).expect("write text");
            return;
        }
        let mut sorted = runs.to_vec();
        sorted.sort_by_key(|run| run.start);
        let char_count = text.chars().count();
        for (index, run) in sorted.iter().enumerate() {
            let start = run.start.min(char_count);
            let end = sorted
                .get(index + 1)
                .map(|next| next.start.min(char_count))
                .unwrap_or(char_count)
                .max(start);
            let slice: String = text.chars().skip(start).take(end - start).collect();
            self.write_indent(out, indent);
            out.push_str("<s");
            // CDXString uses 0xFFFF as an inheritance sentinel for each
            // style component. Emitting it as a literal face (65535) turns
            // every style bit on; omitting the CDXML attribute preserves the
            // containing text/document style, as ChemDraw does.
            if run.font != u16::MAX {
                write!(out, " font=\"{}\"", run.font).expect("write text font");
            }
            if run.size != u16::MAX as f64 / 20.0 {
                write!(out, " size=\"{}\"", fmt_num(run.size)).expect("write text size");
            }
            if run.face != u16::MAX {
                write!(out, " face=\"{}\"", run.face).expect("write text face");
            }
            if run.color != u16::MAX {
                write!(out, " color=\"{}\"", run.color).expect("write text color");
            }
            writeln!(out, ">{}</s>", escape_text(&slice)).expect("write styled text");
        }
    }

    fn write_indent(&self, out: &mut String, indent: usize) {
        for _ in 0..indent {
            out.push(' ');
        }
    }
}

// Cell pages and the canvas share a document-wide object ID space.
// Retain the original binary fields only at the object's current location.
fn moved_page_sources<'a>(
    source: &'a InterchangeObject,
    generated: &crate::cdxml::XmlNode,
) -> BTreeMap<String, &'a InterchangeObject> {
    fn locations(node: &crate::cdxml::XmlNode, pages: &mut BTreeMap<String, String>) {
        for child in &node.children {
            if node.name == "page" && matches!(child.name.as_str(), "fragment" | "graphic" | "arrow" | "t") {
                if let Some(id) = child.attr("id") {
                    pages.insert(id.to_owned(), node.attr("id").unwrap_or_default().to_owned());
                }
            }
            locations(child, pages);
        }
    }
    fn find<'a>(node: &'a InterchangeObject, pages: &BTreeMap<String, String>, moved: &mut BTreeMap<String, &'a InterchangeObject>) {
        for child in &node.children {
            if node.name == "page" {
                if let Some(id) = &child.id {
                    if pages.get(id).is_some_and(|page| page != node.id.as_deref().unwrap_or_default()) {
                        moved.insert(id.clone(), child);
                    }
                }
            }
            find(child, pages, moved);
        }
    }
    let mut pages = BTreeMap::new();
    locations(generated, &mut pages);
    let mut moved = BTreeMap::new();
    find(source, &pages, &mut moved);
    moved
}

struct CdxWriter<'a> {
    moved: BTreeMap<String, &'a InterchangeObject>,
    next_id: u32,
    source: Option<&'a InterchangeObject>,
}

impl<'a> CdxWriter<'a> {
    fn new(source: Option<&'a InterchangeObject>) -> Self {
        Self {
            moved: BTreeMap::new(),
            next_id: 5000,
            source,
        }
    }

    fn write(mut self, root: &crate::cdxml::xml::XmlNode) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        out.extend_from_slice(CDX_HEADER);
        self.write_object(root, self.source, &mut out)?;
        out.extend_from_slice(&[0, 0, 0, 0]);
        Ok(out)
    }

    fn write_object(
        &mut self,
        node: &crate::cdxml::xml::XmlNode,
        source: Option<&InterchangeObject>,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let Some(tag) = object_tag(&node.name) else {
            match node.name.as_str() {
                "stoichiometrygrid" | "sgcomponent" => {
                    return Err(
                        "CDX has no verified StoichiometryGrid object or property tags; save as CCJS or CDXML"
                            .to_string(),
                    );
                }
                _ => {}
            }
            return Ok(());
        };
        write_u16(out, tag);
        write_u32(out, self.xml_id(node));
        let mut written_properties = BTreeSet::new();

        if node.name == "objecttag"
            && node.attr("Value").is_some()
            && matches!(node.attr("TagType"), None | Some("Unknown"))
        {
            write_property(out, 0x0D00, &3i16.to_le_bytes());
            written_properties.insert(0x0D00);
        }
        for (key, value) in &node.attrs {
            if key == "id" || (node.name == "t" && key == "UTF8Text") {
                continue;
            }
            if node.name == "objecttag" {
                if key == "TagType" && written_properties.contains(&0x0D00) {
                    continue;
                }
                if key == "Value" {
                    let bytes = encode_object_tag_value(node.attr("TagType"), value)?;
                    write_property(out, 0x0D05, &bytes);
                    written_properties.insert(0x0D05);
                    continue;
                }
            }
            if node.name == "spectrum" && matches!(key.as_str(), "YLow" | "YScale") {
                // YLow/YScale are the CDXML storage transform. CDX stores the
                // decoded double array directly, as ChemDraw's own writer does.
                continue;
            }
            if matches!(node.name.as_str(), "gepplate" | "geplane" | "gepband") {
                let invalid = || {
                    format!("Cannot encode gel electrophoresis {key}={value} in CDX; save as CCJS or CDXML")
                };
                let number = || {
                    value
                        .parse::<f64>()
                        .ok()
                        .filter(|x| x.is_finite())
                        .ok_or_else(invalid)
                };
                // ChemDraw stores axis and band values as signed integers. Never
                // truncate a fractional band into a different experimental value.
                let integer = || -> Result<Vec<u8>, String> {
                    let x = number()?;
                    if x != f64::from(x as i32) {
                        return Err(invalid());
                    }
                    Ok((x as i32).to_le_bytes().to_vec())
                };
                let property = match (node.name.as_str(), key.as_str()) {
                    ("gepplate", "UnitID") => Some((0x0AB4, integer()?)),
                    ("gepplate", "StartRange") => Some((0x0AB5, integer()?)),
                    ("gepplate", "EndRange") => Some((0x0AB6, integer()?)),
                    ("gepplate", "AxisWidth") => Some((0x0ABA, number()?.to_le_bytes().to_vec())),
                    ("gepband", "BandValue") => Some((0x0AB8, integer()?)),
                    ("gepband", "CurveType") => Some((
                        0x0A08,
                        value
                            .parse::<u16>()
                            .map_err(|_| invalid())?
                            .to_le_bytes()
                            .to_vec(),
                    )),
                    ("gepband", "Width" | "Height") => {
                        Some((if key == "Width" { 0x0812 } else { 0x0813 }, integer()?))
                    }
                    ("gepplate", "ShowBorders" | "ShowScale") | ("gepband", "ShowValue") => {
                        let tag = match key.as_str() {
                            "ShowBorders" => 0x0AA4,
                            "ShowScale" => 0x0AB3,
                            _ => 0x0AB7,
                        };
                        written_properties.insert(tag);
                        match value.as_str() {
                            "yes" | "true" | "1" => write_property(out, tag, &[]),
                            "no" | "false" | "0" => (),
                            _ => return Err(invalid()),
                        }
                        continue;
                    }
                    (_, "LabelText") if !value.is_empty() => return Err(invalid()),
                    (_, "LabelsAngle") if number()? != 0.0 => return Err(invalid()),
                    _ => None,
                };
                if let Some((tag, bytes)) = property {
                    write_property(out, tag, &bytes);
                    written_properties.insert(tag);
                    continue;
                }
            }
            if matches!(
                node.name.as_str(),
                "tlcplate" | "tlcspot" | "gepplate" | "gepband"
            ) && key == "alpha"
            {
                // ChemDraw's native plate opacity uses an unsigned 16-bit
                // fraction. Older ChemSema records used 0x0303 instead.
                let alpha = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && (0.0..=65535.0).contains(v))
                    .ok_or_else(|| format!("invalid plate or feature alpha: {value}"))?;
                let scaled = if alpha <= 1.0 { alpha * 65535.0 } else { alpha };
                write_property(out, 0x0306, &(scaled.round() as u16).to_le_bytes());
                written_properties.extend([0x0303, 0x0306]);
                continue;
            }
            let spot_extent =
                if node.name == "tlcspot" && matches!(key.as_str(), "Width" | "Height") {
                    // The TLC CDXML writer emits these two extents as fixed-point integers.
                    // The binary coordinate encoder takes printing points.
                    value
                        .parse::<f64>()
                        .ok()
                        .map(|raw| crate::cdxml::normalize_tlc_spot_extent(raw).to_string())
                } else {
                    None
                };
            let spectrum_enum_value = if node.name == "spectrum" {
                match key.as_str() {
                    "Class" => Some(
                        crate::SpectrumClass::from_cdxml(Some(value))?
                            .cdx_value()
                            .to_string(),
                    ),
                    "XType" => Some(
                        crate::SpectrumXAxisType::from_cdxml(Some(value))?
                            .cdx_value()
                            .to_string(),
                    ),
                    "YType" => Some(
                        crate::SpectrumYAxisType::from_cdxml(Some(value))?
                            .cdx_value()
                            .to_string(),
                    ),
                    _ => None,
                }
            } else {
                None
            };
            let value = spot_extent
                .as_deref()
                .or(spectrum_enum_value.as_deref())
                .unwrap_or(value);
            if let Some((prop_tag, bytes)) = encode_plasmid_property(&node.name, key, value)
                .or_else(|| encode_property(key, value))
            {
                write_property(out, prop_tag, &bytes);
                written_properties.insert(prop_tag);
            }
        }

        if node.name == "CDXML" {
            if let Some(color_table) = node.direct_children("colortable").next() {
                write_property(out, 0x0300, &encode_color_table(color_table));
                written_properties.insert(0x0300);
            }
            if let Some(font_table) = node.direct_children("fonttable").next() {
                write_property(out, 0x0100, &encode_font_table(font_table));
                written_properties.insert(0x0100);
            }
        }

        if node.name == "t" {
            let styled = encode_cdx_string(node);
            write_property(out, 0x0700, &styled);
            written_properties.insert(0x0700);
            if let Some(text) = node.attr("UTF8Text") {
                let run_text = node
                    .direct_children("s")
                    .map(|run| run.full_text())
                    .collect::<String>();
                // Readers such as ChemDraw prefer UTF8Text. Give that mirror
                // the styled runs when their byte offsets belong to its text.
                if !run_text.is_empty() && run_text == text {
                    write_property(out, 0x0709, &styled);
                } else {
                    write_property(out, 0x0709, &encode_plain_cdx_string(text));
                }
                written_properties.insert(0x0709);
            }
        }
        if node.name == "spectrum" {
            let y_low = node
                .attr("YLow")
                .map(str::parse::<f64>)
                .transpose()
                .map_err(|_| "invalid spectrum YLow while writing CDX".to_string())?
                .unwrap_or(0.0);
            let y_scale = node
                .attr("YScale")
                .map(str::parse::<f64>)
                .transpose()
                .map_err(|_| "invalid spectrum YScale while writing CDX".to_string())?
                .unwrap_or(1.0);
            let mut bytes = Vec::new();
            for token in node.full_text().split_whitespace() {
                let raw = token.parse::<f64>().map_err(|_| {
                    format!("invalid spectrum data point '{token}' while writing CDX")
                })?;
                let value = y_low + raw * y_scale;
                if !value.is_finite() {
                    return Err(format!(
                        "non-finite spectrum data point '{token}' while writing CDX"
                    ));
                }
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            if bytes.is_empty() {
                return Err("spectrum has no data points while writing CDX".to_string());
            }
            write_property(out, 0x0A86, &bytes);
            written_properties.insert(0x0A86);
        }
        for represent in node.direct_children("represent") {
            let Some(object) = represent.attr("object") else {
                continue;
            };
            let Some(attribute) = represent.attr("attribute") else {
                continue;
            };
            let Some((property_tag, _)) = official_property_tag_and_type(attribute) else {
                continue;
            };
            let lexical = format!("{object} 0x{property_tag:04X}");
            if let Some(bytes) = encode_represents_property(&lexical) {
                write_property(out, 0x000E, &bytes);
                written_properties.insert(0x000E);
            }
        }

        if let Some(source) = source {
            for property in ordered_interchange_properties(source) {
                let Some(prop_tag) = property.cdx_tag.as_deref().and_then(parse_hex_u16) else {
                    continue;
                };
                // Neutral atoms omit Charge. Never restore the removed
                // charge from a previous binary export.
                // The generated CDXML already merges partial source visibility.
                // A missing Visible now means visible, including after Show All.
                if prop_tag == 0x0011
                    && matches!(
                        node.name.as_str(),
                        "n" | "b" | "fragment" | "group" | "graphic" | "curve" | "arrow" | "t"
                        | "table" | "spectrum" | "embeddedobject" | "stoichiometrygrid"
                        | "geometry" | "constraint"
                    )
                {
                    continue;
                }
                if node.name == "n" && prop_tag == 0x0421 {
                    continue;
                }
                if node.name == "tlcspot" && matches!(property.name.as_str(), "ShowRf" | "Visible")
                {
                    continue;
                }
                if written_properties.contains(&prop_tag) {
                    continue;
                }
                if node.name == "embeddedobject"
                    && node.attr("EnhancedMetafile").is_some()
                    && matches!(prop_tag, 0x0A69 | 0x0A6D)
                {
                    // Export normalized this compressed container to plain EMF.
                    // Do not revive its old compressed mirror from interchange.
                    continue;
                }
                let encoded = (!property.value.is_empty())
                    .then(|| {
                        if matches!(
                            property_schema(prop_tag).map(|s| s.kind),
                            Some(PropertyKind::Base64Binary)
                        ) {
                            return encode_property(&property.name, &property.value)
                                .map(|(_, bytes)| bytes);
                        }
                        property
                            .cdx_type
                            .as_deref()
                            .and_then(|kind| encode_official_lexical(kind, &property.value))
                    })
                    .flatten();
                if let Some(bytes) = encoded.or_else(|| {
                    property
                        .raw_base64
                        .as_deref()
                        .and_then(|value| BASE64.decode(value).ok())
                }) {
                    write_property(out, prop_tag, &bytes);
                }
            }
        }

        let generated_children: Vec<_> = node
            .children
            .iter()
            .filter(|child| !is_cdx_helper_name(&child.name))
            .collect();
        let mut used_generated = BTreeSet::new();
        if let Some(source) = source {
            for source_child in source
                .children
                .iter()
                .filter(|child| !is_cdx_helper_name(&child.name))
            {
                if matches!(
                    (node.name.as_str(), source_child.name.as_str()),
                    ("table", "page")
                        | ("tlcplate", "tlclane")
                        | ("tlclane", "tlcspot")
                        | ("gepplate", "geplane")
                        | ("geplane", "gepband")
                ) {
                    continue;
                }
                if node.name == "page" && source_child.id.as_ref().is_some_and(|id|
                    self.moved.get(id).is_some_and(|m| std::ptr::eq(*m, source_child)))
                {
                    continue;
                }
                let generated_index = generated_children
                    .iter()
                    .enumerate()
                    .find(|(index, child)| {
                        !used_generated.contains(index)
                            && interchange_matches_xml(source_child, child)
                    })
                    .map(|(index, _)| index)
                    .or_else(|| {
                        generated_children
                            .iter()
                            .enumerate()
                            .find(|(index, child)| {
                                !used_generated.contains(index) && source_child.name == child.name
                                    && !(node.name == "page" && child.attr("id").is_some_and(|id| self.moved.contains_key(id)))
                            })
                            .map(|(index, _)| index)
                    });
                if let Some(index) = generated_index
                    .filter(|index| object_tag(&generated_children[*index].name).is_some())
                {
                    used_generated.insert(index);
                    self.write_object(generated_children[index], Some(source_child), out)?;
                } else {
                    self.write_raw_interchange_object(source_child, out)?;
                }
            }
        }
        for (index, child) in generated_children.into_iter().enumerate() {
            if !used_generated.contains(&index) {
                let original = if matches!(
                    (node.name.as_str(), child.name.as_str()),
                    ("table", "page")
                        | ("tlcplate", "tlclane")
                        | ("tlclane", "tlcspot")
                        | ("gepplate", "geplane")
                        | ("geplane", "gepband")
                ) {
                    source.and_then(|parent| {
                        parent
                            .children
                            .iter()
                            .find(|candidate| interchange_matches_xml(candidate, child))
                    })
                } else {
                    None
                };
                let original = original.or_else(|| {
                    if node.name != "page" { return None; }
                    self.moved.get(child.attr("id")?).copied().filter(|src| src.name == child.name)
                });
                self.write_object(child, original, out)?;
            }
        }
        write_u16(out, 0);
        Ok(())
    }

    fn write_raw_interchange_object(
        &mut self,
        object: &InterchangeObject,
        out: &mut Vec<u8>,
    ) -> Result<(), String> {
        let tag = object
            .format_tag
            .as_deref()
            .and_then(parse_hex_u16)
            .or_else(|| object_tag(&object.name))
            .ok_or_else(|| format!("CDX object '{}' has no writable object tag", object.name))?;
        write_u16(out, tag);
        let id = object
            .id
            .as_deref()
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| {
                let id = self.next_id;
                self.next_id += 1;
                id
            });
        write_u32(out, id);
        for property in ordered_interchange_properties(object) {
            let Some(prop_tag) = property.cdx_tag.as_deref().and_then(parse_hex_u16) else {
                continue;
            };
            let bytes = (!property.value.is_empty())
                .then(|| {
                    if matches!(
                        property_schema(prop_tag).map(|s| s.kind),
                        Some(PropertyKind::Base64Binary)
                    ) {
                        return encode_property(&property.name, &property.value)
                            .map(|(_, bytes)| bytes);
                    }
                    property
                        .cdx_type
                        .as_deref()
                        .and_then(|kind| encode_official_lexical(kind, &property.value))
                })
                .flatten()
                .or_else(|| {
                    property
                        .raw_base64
                        .as_deref()
                        .and_then(|value| BASE64.decode(value).ok())
                })
                .ok_or_else(|| {
                    format!(
                        "CDX property {} on object {} has no valid rawBase64 payload",
                        property.cdx_tag.as_deref().unwrap_or("unknown"),
                        object.name
                    )
                })?;
            write_property(out, prop_tag, &bytes);
        }
        for child in &object.children {
            if !matches!(
                child.name.as_str(),
                "s" | "font" | "color" | "fonttable" | "colortable" | "represent"
            ) {
                self.write_raw_interchange_object(child, out)?;
            }
        }
        write_u16(out, 0);
        Ok(())
    }

    fn xml_id(&mut self, node: &crate::cdxml::xml::XmlNode) -> u32 {
        if let Some(id) = node.attr("id").and_then(|value| value.parse::<u32>().ok()) {
            id
        } else {
            let id = self.next_id;
            self.next_id += 1;
            id
        }
    }
}

#[derive(Debug, Clone)]
struct FontRecord {
    id: u16,
    charset: u16,
    name: String,
}

#[derive(Debug, Clone)]
struct FontTable {
    fonts: Vec<FontRecord>,
}

impl FontTable {
    fn into_node(self) -> CdxNode {
        let children = self
            .fonts
            .into_iter()
            .map(|font| {
                let mut attrs = BTreeMap::new();
                attrs.insert("id".to_string(), font.id.to_string());
                attrs.insert(
                    "charset".to_string(),
                    charset_name(font.charset).to_string(),
                );
                attrs.insert("name".to_string(), font.name);
                CdxNode {
                    name: "font".to_string(),
                    tag: 0,
                    id: font.id as u32,
                    attrs,
                    properties: Vec::new(),
                    text_runs: Vec::new(),
                    text: None,
                    children: Vec::new(),
                }
            })
            .collect();
        CdxNode {
            name: "fonttable".to_string(),
            tag: 0x0100,
            id: 0,
            attrs: BTreeMap::new(),
            properties: Vec::new(),
            text_runs: Vec::new(),
            text: None,
            children,
        }
    }
}

struct ColorTable {
    colors: Vec<(u16, u16, u16)>,
}

impl ColorTable {
    fn into_node(self) -> CdxNode {
        let children = self
            .colors
            .into_iter()
            .map(|(r, g, b)| {
                let mut attrs = BTreeMap::new();
                attrs.insert("r".to_string(), fmt_num(r as f64 / 65_535.0));
                attrs.insert("g".to_string(), fmt_num(g as f64 / 65_535.0));
                attrs.insert("b".to_string(), fmt_num(b as f64 / 65_535.0));
                CdxNode {
                    name: "color".to_string(),
                    tag: 0,
                    id: 0,
                    attrs,
                    properties: Vec::new(),
                    text_runs: Vec::new(),
                    text: None,
                    children: Vec::new(),
                }
            })
            .collect();
        CdxNode {
            name: "colortable".to_string(),
            tag: 0x0300,
            id: 0,
            attrs: BTreeMap::new(),
            properties: Vec::new(),
            text_runs: Vec::new(),
            text: None,
            children,
        }
    }
}

struct ParsedText {
    text: String,
    runs: Vec<CdxTextRun>,
}

#[derive(Clone, Copy)]
struct PropertySchema {
    name: &'static str,
    kind: PropertyKind,
}

#[derive(Clone, Copy)]
enum PropertyKind {
    String,
    Binary,
    Base64Binary,
    Point2D,
    Point3D,
    Rectangle,
    Coordinate,
    Int8,
    UInt8,
    Int16,
    UInt16,
    LineHeightInt16,
    LineHeightUInt16,
    Fixed16_16,
    UInt32,
    Float64,
    Boolean,
    BooleanImplied,
    BondOrder,
    BondSpacing,
    AngleTenths,
    FontStyle,
    ObjectIdArray,
    Int16ListWithCounts,
    Enum8(&'static [(i16, &'static str)]),
    Enum(&'static [(i16, &'static str)]),
    BitFlags(&'static [(i16, &'static str)]),
}

const OBJECT_TAG_TYPES: &[(i16, &str)] =
    &[(0, "Unknown"), (1, "Double"), (2, "Long"), (3, "String")];
const DRAWING_SPACE: &[(i16, &str)] = &[(0, "pages"), (1, "poster")];
const PAGE_DEFINITION: &[(i16, &str)] = &[
    (0, "Undefined"),
    (1, "Center"),
    (2, "TL4"),
    (3, "IDTerm"),
    (4, "FlushLeft"),
    (5, "FlushRight"),
    (6, "Reaction1"),
    (7, "Reaction2"),
    (8, "MulticolumnTL4"),
    (9, "MulticolumnNonTL4"),
    (10, "UserDefined"),
];
const BOND_DISPLAY: &[(i16, &str)] = &[
    (0, "Solid"),
    (1, "Dash"),
    (2, "Hash"),
    (3, "WedgedHashBegin"),
    (4, "WedgedHashEnd"),
    (5, "Bold"),
    (6, "WedgeBegin"),
    (7, "WedgeEnd"),
    (8, "Wavy"),
    (9, "HollowWedgeBegin"),
    (10, "HollowWedgeEnd"),
    (11, "WavyWedgeBegin"),
    (12, "WavyWedgeEnd"),
    (13, "Dot"),
    (14, "DashDot"),
];
const DOUBLE_POSITION: &[(i16, &str)] = &[
    (0, "Center"),
    (1, "Right"),
    (2, "Left"),
    (256, "Center"),
    (257, "Right"),
    (258, "Left"),
];
const ATOM_STEREO: &[(i16, &str)] = &[
    (0, "U"),
    (1, "N"),
    (2, "R"),
    (3, "S"),
    (4, "r"),
    (5, "s"),
    (6, "u"),
];
const ATOM_RADICAL: &[(i16, &str)] = &[(0, "None"), (1, "Singlet"), (2, "Doublet"), (3, "Triplet")];
const ISOTOPIC_ABUNDANCE: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "Any"),
    (2, "Natural"),
    (3, "Enriched"),
    (4, "Deficient"),
    (5, "Nonnatural"),
];
const RING_BOND_COUNT: &[(i16, &str)] = &[
    (-1, "Unspecified"),
    (0, "NoRingBonds"),
    (1, "AsDrawn"),
    (2, "SimpleRing"),
    (3, "Fusion"),
    (4, "SpiroOrHigher"),
];
const UNSATURATED_BONDS: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "MustBeAbsent"),
    (2, "MustBePresent"),
];
const QUERY_TRANSLATION: &[(i16, &str)] = &[(0, "Equal"), (1, "Broad"), (2, "Narrow"), (3, "Any")];
const ATOM_REACTION_STEREO: &[(i16, &str)] =
    &[(0, "Unspecified"), (1, "Inversion"), (2, "Retention")];
const BOND_TOPOLOGY: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "Ring"),
    (2, "Chain"),
    (3, "RingOrChain"),
];
const BOND_REACTION_PARTICIPATION: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "ReactionCenter"),
    (2, "MakeOrBreak"),
    (3, "ChangeType"),
    (4, "MakeAndChange"),
    (5, "NotReactionCenter"),
    (6, "NoChange"),
    (7, "Unmapped"),
];
const BOND_STEREO: &[(i16, &str)] = &[(0, "U"), (1, "N"), (2, "E"), (3, "Z")];
const NODE_TYPE: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "Element"),
    (2, "ElementList"),
    (3, "ElementListNickname"),
    (4, "Nickname"),
    (5, "Fragment"),
    (6, "Formula"),
    (7, "GenericNickname"),
    (8, "AnonymousAlternativeGroup"),
    (9, "NamedAlternativeGroup"),
    (10, "MultiAttachment"),
    (11, "VariableAttachment"),
    (12, "ExternalConnectionPoint"),
    (13, "LinkNode"),
];
const EXTERNAL_CONNECTION_TYPE: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "Diamond"),
    (2, "Star"),
    (3, "PolymerBead"),
    (4, "Wavy"),
    (5, "Residue"),
    (6, "Peptide"),
    (7, "DNA"),
    (8, "RNA"),
    (9, "Terminus"),
    (10, "Sulfide"),
    (11, "Nucleotide"),
    (12, "UnlinkedBranch"),
];
const LABEL_DISPLAY: &[(i16, &str)] = &[
    (0, "Auto"),
    (1, "Left"),
    (2, "Center"),
    (3, "Right"),
    (4, "Above"),
    (5, "Below"),
];
const JUSTIFICATION: &[(i16, &str)] = &[
    (-1, "Right"),
    (0, "Left"),
    (1, "Center"),
    (2, "Full"),
    (3, "Above"),
    (4, "Below"),
    (5, "Auto"),
    (6, "Best"),
];
const LABEL_ALIGNMENT: &[(i16, &str)] = &[
    (0, "Auto"),
    (1, "Left"),
    (2, "Center"),
    (3, "Right"),
    (4, "Above"),
    (5, "Below"),
    (6, "Best"),
];
const GRAPHIC_TYPE: &[(i16, &str)] = &[
    (1, "Line"),
    (2, "Arc"),
    (3, "Rectangle"),
    (4, "Oval"),
    (5, "Orbital"),
    (6, "Bracket"),
    (7, "Symbol"),
];
const BRACKET_TYPE: &[(i16, &str)] = &[
    (0, "RoundPair"),
    (1, "SquarePair"),
    (2, "CurlyPair"),
    (3, "Square"),
    (4, "Curly"),
    (5, "Round"),
];
const POSITIONING_TYPE: &[(i16, &str)] =
    &[(0, "auto"), (1, "angle"), (2, "offset"), (3, "absolute")];
const GEOMETRIC_FEATURE: &[(i16, &str)] = &[
    (1, "PointFromPointPointDistance"),
    (2, "PointFromPointPointPercentage"),
    (3, "PointFromPointNormalDistance"),
    (4, "LineFromPoints"),
    (5, "PlaneFromPoints"),
    (6, "PlaneFromPointLine"),
    (7, "CentroidFromPoints"),
    (8, "NormalFromPointPlane"),
];
const CONSTRAINT_TYPE: &[(i16, &str)] = &[(1, "Distance"), (2, "Angle"), (3, "ExclusionSphere")];
const SYMBOL_TYPE: &[(i16, &str)] = &[
    (0, "LonePair"),
    (1, "Electron"),
    (2, "RadicalCation"),
    (3, "RadicalAnion"),
    (4, "CirclePlus"),
    (5, "CircleMinus"),
    (6, "Dagger"),
    (7, "DoubleDagger"),
    (8, "Plus"),
    (9, "Minus"),
    (10, "Racemic"),
    (11, "Absolute"),
    (12, "Relative"),
];
const LINE_TYPE: &[(i16, &str)] = &[(0, "Solid"), (1, "Dashed"), (2, "Bold"), (4, "Wavy")];
const TABLE_SIDE: &[(i16, &str)] = &[(1, "top"), (2, "left"), (3, "bottom"), (4, "right")];
const RECTANGLE_TYPE: &[(i16, &str)] = &[
    (0, "Plain"),
    (1, "RoundEdge"),
    (2, "Shadow"),
    (4, "Shaded"),
    (8, "Filled"),
    (16, "Dashed"),
    (32, "Bold"),
];
const OVAL_TYPE: &[(i16, &str)] = &[
    (0, "Plain"),
    (1, "Circle"),
    (2, "Shaded"),
    (4, "Filled"),
    (8, "Dashed"),
    (16, "Bold"),
    (32, "Shadowed"),
];
const ARROW_TYPE: &[(i16, &str)] = &[
    (0, "NoHead"),
    (1, "HalfHead"),
    (2, "FullHead"),
    (4, "Resonance"),
    (8, "Equilibrium"),
    (16, "Hollow"),
    (32, "RetroSynthetic"),
    (64, "NoGo"),
    (128, "Dipole"),
];
const ARROW_HEAD_TYPE: &[(i16, &str)] = &[
    (0, "Unspecified"),
    (1, "Solid"),
    (2, "Hollow"),
    (3, "Angle"),
];
// Modern Arrow objects use a different enum from legacy Graphic/ArrowType.
// Values 2..4 are confirmed by ChemDraw's own CDXML -> CDX round trip.
const ARROW_HEAD_POSITION: &[(i16, &str)] = &[
    (0, "None"),
    (1, "Unspecified"),
    (2, "Full"),
    (3, "HalfLeft"),
    (4, "HalfRight"),
];
const NO_GO: &[(i16, &str)] = &[(0, "None"), (1, "None"), (2, "Cross"), (3, "Hash")];
const FILL_TYPE: &[(i16, &str)] = &[(0, "Unspecified"), (1, "None"), (2, "Solid"), (3, "Shaded")];
const BIO_SHAPE_TYPE: &[(i16, &str)] = &[
    (0, "Undefined"),
    (1, "1SubstrateEnzyme"),
    (2, "2SubstrateEnzyme"),
    (3, "Receptor"),
    (4, "GProteinAlpha"),
    (5, "GProteinBeta"),
    (6, "GProteinGamma"),
    (7, "Immunoglobin"),
    (8, "IonChannel"),
    (9, "EndoplasmicReticulum"),
    (10, "Golgi"),
    (11, "MembraneLine"),
    (12, "MembraneArc"),
    (13, "MembraneEllipse"),
    (14, "MembraneMicelle"),
    (15, "DNA"),
    (16, "HelixProtein"),
    (17, "Mitochondrion"),
    (18, "Cloud"),
    (19, "tRNA"),
    (20, "RibosomeA"),
    (21, "RibosomeB"),
];
const ORBITAL_TYPE: &[(i16, &str)] = &[
    (0, "s"),
    (1, "oval"),
    (2, "lobe"),
    (3, "p"),
    (4, "hybridPlus"),
    (5, "hybridMinus"),
    (6, "dz2Plus"),
    (7, "dz2Minus"),
    (8, "dxy"),
    (256, "sShaded"),
    (257, "ovalShaded"),
    (258, "lobeShaded"),
    (512, "sFilled"),
    (513, "ovalFilled"),
    (514, "lobeFilled"),
    (515, "pFilled"),
    (516, "hybridPlusFilled"),
    (517, "hybridMinusFilled"),
    (518, "dz2PlusFilled"),
    (519, "dz2MinusFilled"),
    (520, "dxyFilled"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_emf_cdx_import_preserves_bytes_and_exposes_a_preview() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/embedded_object_previews.json"
        ))
        .unwrap();
        let fixture = fixtures["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["format"] == "CompressedEnhancedMetafile")
            .unwrap();
        let compressed = BASE64
            .decode(fixture["dataBase64"].as_str().unwrap())
            .unwrap();
        let size = fixture["uncompressedSize"].as_u64().unwrap() as u32;
        for reverse_order in [false, true] {
            for invalid_size in [false, true] {
                let mut cdx = CDX_HEADER.to_vec();
                for (tag, id) in [(0x8000, 1), (0x8001, 2), (0x8009, 3)] {
                    write_u16(&mut cdx, tag);
                    write_u32(&mut cdx, id);
                }
                write_property(&mut cdx, 0x0204, &encode_rectangle("10 20 40 60").unwrap());
                let size_bytes = (size + u32::from(invalid_size)).to_le_bytes();
                let mut fields = [
                    (0x0A69, compressed.as_slice()),
                    (0x0A6D, size_bytes.as_slice()),
                ];
                if reverse_order {
                    fields.reverse();
                }
                for (tag, bytes) in fields {
                    write_property(&mut cdx, tag, bytes);
                }
                cdx.extend_from_slice(&[0; 8]);

                let document = parse_cdx_document(&cdx, None).expect("compressed image imports");
                let resource = document
                    .resources
                    .values()
                    .find_map(|resource| resource.data.as_embedded_object())
                    .expect("image retained");
                assert_eq!(BASE64.decode(&resource.data_base64).unwrap(), compressed);
                if invalid_size {
                    assert_eq!(
                        resource.preview_status,
                        crate::EmbeddedPreviewStatus::DecodeError
                    );
                    assert!(resource.preview.is_none());
                    continue;
                }
                assert_eq!(
                    resource.preview_status,
                    crate::EmbeddedPreviewStatus::Decoded
                );
                let preview = resource.preview.as_ref().unwrap();
                assert_eq!((preview.pixel_width, preview.pixel_height), (2, 3));
                let source = &document.interchange["cdx"].root.children[0].children[0];
                assert_eq!(
                    source.properties["CompressedEnhancedMetafile"].value,
                    BASE64.encode(&compressed)
                );
                let exported = document_to_cdx(&document).expect("image exports");
                let tree = CdxReader::new(&exported).read().unwrap();
                fn check(node: &CdxNode) {
                    assert!(!node
                        .properties
                        .iter()
                        .any(|p| matches!(p.tag, 0x0A69 | 0x0A6D)));
                    for child in &node.children {
                        check(child);
                    }
                }
                check(&tree);
                let reopened = parse_cdx_document(&exported, None).unwrap();
                let restored = reopened
                    .resources
                    .values()
                    .find_map(|r| r.data.as_embedded_object())
                    .unwrap();
                assert_eq!(
                    restored.preview_status,
                    crate::EmbeddedPreviewStatus::Decoded
                );
                assert_eq!(restored.format, "EnhancedMetafile");
            }
        }
    }

    #[test]
    fn cdx_string_ffff_style_components_remain_inherited() {
        let text = CdxNode {
            name: "t".to_string(),
            tag: 0x8006,
            id: 2,
            attrs: BTreeMap::from([("id".to_string(), "2".to_string())]),
            properties: Vec::new(),
            text_runs: vec![CdxTextRun {
                start: 0,
                font: u16::MAX,
                face: u16::MAX,
                size: 20.0,
                color: u16::MAX,
            }],
            text: Some("BINAP".to_string()),
            children: Vec::new(),
        };
        let root = CdxNode {
            name: "CDXML".to_string(),
            tag: 0x8000,
            id: 1,
            attrs: BTreeMap::from([("id".to_string(), "1".to_string())]),
            properties: Vec::new(),
            text_runs: Vec::new(),
            text: None,
            children: vec![text],
        };
        let decoded = CdxmlWriter::new().write(&root);
        assert!(decoded.contains("<s size=\"20\">BINAP</s>"));
        assert!(!decoded.contains("65535"));
    }

    #[test]
    fn cdx_font_style_ffff_components_remain_inherited() {
        let mut cdx = CDX_HEADER.to_vec();
        write_u16(&mut cdx, 0x8000);
        write_u32(&mut cdx, 1);
        write_property(
            &mut cdx,
            0x080B,
            &[0xff, 0xff, 0xff, 0xff, 0xc8, 0x00, 0xff, 0xff],
        );
        write_u16(&mut cdx, 0);
        write_u16(&mut cdx, 0);

        let decoded = cdx_to_cdxml(&cdx).expect("font style should decode");
        assert!(decoded.contains("CaptionSize=\"10\""));
        assert!(!decoded.contains("CaptionFont="));
        assert!(!decoded.contains("CaptionFace="));
        assert!(!decoded.contains("CaptionColor="));
        assert!(!decoded.contains("65535"));
    }

    #[test]
    fn cdx_int16_properties_accept_legacy_single_byte_storage() {
        assert_eq!(
            decode_property(0x0402, &[7], None),
            Some(("Element", "7".to_string()))
        );
        assert_eq!(
            encode_property("Element", "7"),
            Some((0x0402, 7_i16.to_le_bytes().to_vec()))
        );
    }

    #[test]
    fn object_tag_value_is_decoded_after_its_type_and_invalid_numbers_are_rejected() {
        let input =
            r#"<CDXML><page id="1"><objecttag id="2" TagType="Long" Value="-37"/></page></CDXML>"#;
        let mut bytes = cdxml_to_cdx(input).unwrap();
        let pair = [0, 13, 2, 0, 2, 0, 5, 13, 4, 0, 219, 255, 255, 255];
        let pos = bytes.windows(pair.len()).position(|w| w == pair).unwrap();
        bytes[pos..pos + pair.len()].rotate_left(6);
        assert!(cdx_to_cdxml(&bytes).unwrap().contains("Value=\"-37\""));
        assert!(decode_object_tag_value(Some("Long"), &[1, 2]).is_err());
        assert!(decode_object_tag_value(Some("Double"), &f64::NAN.to_le_bytes()).is_err());
        assert!(encode_object_tag_value(Some("Long"), "2147483648").is_err());
        assert!(encode_object_tag_value(Some("Double"), "inf").is_err());
    }

    #[test]
    fn object_tag_values_preserve_types_flags_and_bytes() {
        for (kind, code, value, expected) in [
            ("String", 3u16, "sample-17", b"sample-17".to_vec()),
            ("String", 3, "实验 A", "实验 A".as_bytes().to_vec()),
            ("Long", 2, "-2147483648", i32::MIN.to_le_bytes().to_vec()),
            (
                "Double",
                1,
                "-12.0625",
                (-12.0625f64).to_le_bytes().to_vec(),
            ),
        ] {
            let xml = format!(
                r#"<CDXML><page id="1"><objecttag id="2" Name="sample" TagType="{kind}" Value="{value}" Persistent="no" Tracking="no"/></page></CDXML>"#
            );
            let bytes = cdxml_to_cdx(&xml).unwrap();
            let decoded = cdx_to_cdxml(&bytes).unwrap();
            for attribute in [
                format!("TagType=\"{kind}\""),
                format!("Value=\"{value}\""),
                "Persistent=\"no\"".into(),
                "Tracking=\"no\"".into(),
            ] {
                assert!(decoded.contains(&attribute), "{decoded}");
            }
            for (tag, data) in [(0x0D00u16, code.to_le_bytes().to_vec()), (0x0D05, expected)] {
                let mut raw = tag.to_le_bytes().to_vec();
                raw.extend_from_slice(&(data.len() as u16).to_le_bytes());
                raw.extend_from_slice(&data);
                assert!(bytes.windows(raw.len()).any(|slice| slice == raw));
            }
        }
    }

    #[test]
    fn cdx_roundtrip_imports_basic_molecule() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE CDXML SYSTEM "http://www.cambridgesoft.com/xml/cdxml.dtd" >
<CDXML CreationProgram="ChemSema" BoundingBox="0 0 120 80" LabelFont="3" LabelSize="10" LabelFace="96" CaptionFont="3" CaptionSize="10" LineWidth="1" BoldWidth="4" BondLength="18" BondSpacing="18" HashSpacing="2.5" MarginWidth="2">
  <colortable>
    <color r="1" g="1" b="1"/>
    <color r="0" g="0" b="0"/>
  </colortable>
  <fonttable>
    <font id="3" charset="iso-8859-1" name="Arial"/>
  </fonttable>
  <page id="1" BoundingBox="0 0 120 80" Width="120" Height="80">
    <fragment id="2" BoundingBox="10 10 60 20">
      <n id="3" p="10 10" Element="6"/>
      <n id="4" p="60 20" Element="8" NumHydrogens="1"/>
      <b id="5" B="3" E="4" Order="1" Display="Dash"/>
    </fragment>
  </page>
</CDXML>
"#;
        let cdx = cdxml_to_cdx(cdxml).expect("CDXML should encode to CDX");
        let decoded = cdx_to_cdxml(&cdx).expect("CDX should decode to CDXML");
        assert!(decoded.contains("<fragment"));
        assert!(decoded.contains("Display=\"Dash\""));
        let doc = parse_cdx_document(&cdx, Some("basic")).expect("CDX should import");
        assert_eq!(doc.resources.len(), 1);
    }

    #[test]
    fn cdx_symbol_type_uses_official_enum_names_and_values() {
        let encoded = encode_property("SymbolType", "Plus").expect("plus symbol should encode");
        assert_eq!(encoded.0, 0x0A07);
        assert_eq!(encoded.1, 8_i16.to_le_bytes());
        let (_, decoded) =
            decode_property(encoded.0, &encoded.1, None).expect("plus symbol should decode");
        assert_eq!(decoded, "Plus");

        let cdxml = r#"<?xml version="1.0" encoding="UTF-8"?>
<CDXML LineWidth="0.6" BondLength="14.4">
  <page id="1">
    <graphic id="2" GraphicType="Symbol" SymbolType="Plus"
      BoundingBox="20 20 20 30"/>
  </page>
</CDXML>"#;
        let cdx = cdxml_to_cdx(cdxml).expect("symbol CDXML should encode");
        let decoded_cdxml = cdx_to_cdxml(&cdx).expect("symbol CDX should decode");
        assert!(
            decoded_cdxml.contains("SymbolType=\"Plus\""),
            "{decoded_cdxml}"
        );
        let document = parse_cdx_document(&cdx, Some("plus symbol"))
            .expect("symbol CDX should import into the document model");
        assert!(document.scene_objects().iter().any(|object| {
            object.object_type == "symbol"
                && object
                    .payload
                    .extra
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    == Some("plus")
        }));
    }

    #[test]
    fn cdx_restrict_implicit_hydrogens_uses_official_implied_boolean_tag() {
        let encoded = encode_property("ImplicitHydrogens", "yes")
            .expect("implicit-hydrogen restriction should encode");
        assert_eq!(encoded.0, 0x0424);
        assert!(encoded.1.is_empty());
        let (_, decoded) = decode_property(encoded.0, &encoded.1, None)
            .expect("implicit-hydrogen restriction should decode");
        assert_eq!(decoded, "yes");

        let cdxml = r#"<?xml version="1.0" encoding="UTF-8"?>
<CDXML><page><fragment>
  <n id="1" p="10 10" Element="6" ImplicitHydrogens="yes">
    <t p="10 10" UTF8Text="C"/>
  </n>
  <n id="2" p="30 10" Element="6"/>
  <b id="3" B="1" E="2"/>
</fragment></page></CDXML>"#;
        let cdx = cdxml_to_cdx(cdxml).expect("query CDXML should encode to CDX");
        let decoded_cdxml = cdx_to_cdxml(&cdx).expect("query CDX should decode");
        assert!(
            decoded_cdxml.contains("ImplicitHydrogens=\"yes\""),
            "{decoded_cdxml}"
        );
        let document = parse_cdx_document(&cdx, Some("atom query"))
            .expect("query CDX should import into the document model");
        let node = document
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.nodes.iter().find(|node| node.id == "1"))
            .expect("query node should survive");
        assert_eq!(
            node.meta
                .pointer("/import/cdxml/restrictImplicitHydrogens")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn cdx_atom_query_enums_use_chemdraw_binary_values() {
        for (name, value, tag, byte) in [
            ("RingBondCount", "NoRingBonds", 0x0425, 0_u8),
            ("RingBondCount", "AsDrawn", 0x0425, 1),
            ("RingBondCount", "SimpleRing", 0x0425, 2),
            ("RingBondCount", "Fusion", 0x0425, 3),
            ("RingBondCount", "SpiroOrHigher", 0x0425, 4),
            ("UnsaturatedBonds", "MustBeAbsent", 0x0426, 1),
            ("UnsaturatedBonds", "MustBePresent", 0x0426, 2),
            ("Translation", "Broad", 0x0438, 1),
            ("Translation", "Narrow", 0x0438, 2),
            ("Translation", "Any", 0x0438, 3),
        ] {
            let encoded = encode_property(name, value).expect("query enum should encode");
            assert_eq!(encoded, (tag, vec![byte]), "{name}={value}");
            let (_, decoded) =
                decode_property(tag, &[byte], None).expect("query enum should decode");
            assert_eq!(decoded, value);
        }
    }

    #[test]
    fn cdx_crossing_bonds_use_official_object_id_array_tag_and_round_trip() {
        let encoded =
            encode_property("CrossingBonds", "20 21").expect("CrossingBonds should encode");
        assert_eq!(encoded.0, 0x060E);
        let (_, decoded) =
            decode_property(encoded.0, &encoded.1, None).expect("CrossingBonds should decode");
        assert_eq!(decoded, "20 21");

        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 120 120" LineWidth="0.6" MarginWidth="1.6">
  <page id="1" BoundingBox="0 0 120 120">
    <fragment id="2">
      <n id="10" p="20 60"/><n id="11" p="100 60"/>
      <n id="12" p="60 20"/><n id="13" p="60 100"/>
      <b id="20" Z="7" B="10" E="11" CrossingBonds="21"/>
      <b id="21" Z="8" B="12" E="13" CrossingBonds="20"/>
    </fragment>
  </page>
</CDXML>"#;
        let cdx = cdxml_to_cdx(cdxml).expect("crossing CDXML should encode");
        let decoded_cdxml = cdx_to_cdxml(&cdx).expect("crossing CDX should decode");
        assert!(
            decoded_cdxml.contains("CrossingBonds=\"21\""),
            "{decoded_cdxml}"
        );
        assert!(
            decoded_cdxml.contains("CrossingBonds=\"20\""),
            "{decoded_cdxml}"
        );

        let imported = parse_cdx_document(&cdx, Some("crossings")).expect("CDX should import");
        let first = document_to_cdx(&imported).expect("crossing CDX should export");
        let reopened = parse_cdx_document(&first, Some("crossings"))
            .expect("exported crossing CDX should reopen");
        let second = document_to_cdx(&reopened).expect("crossing CDX should stabilize");
        assert_eq!(second, first);
    }

    #[test]
    fn cdx_text_preserves_style_runs_as_cdxml_s_elements() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 120 80">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 120 80">
    <t id="2" p="10 10" BoundingBox="10 10 60 25"><s font="3" size="12" face="1" color="0">Hello</s><s font="3" size="8" face="0" color="0">2</s></t>
  </page>
</CDXML>
"#;
        let cdx = cdxml_to_cdx(cdxml).expect("CDXML should encode to CDX");
        let decoded = cdx_to_cdxml(&cdx).expect("CDX should decode to CDXML");
        assert!(decoded.contains("<s font=\"3\" size=\"12\" face=\"1\" color=\"0\">Hello</s>"));
        assert!(decoded.contains("<s font=\"3\" size=\"8\" face=\"0\" color=\"0\">2</s>"));
    }

    #[test]
    fn cdx_unassigned_invisible_text_remains_an_invisible_object_after_export() {
        let source = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 120 80">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 120 80">
    <t id="0" p="10 20" BoundingBox="10 10 60 25" Visible="no"><s font="3" size="12" face="0" color="0">(20)</s></t>
  </page>
</CDXML>
"#;
        let source_cdx = cdxml_to_cdx(source).expect("CDXML should encode to CDX");
        let decoded = cdx_to_cdxml(&source_cdx).expect("CDX should decode to CDXML");
        assert!(decoded.contains("<t"));
        assert!(decoded.contains("id=\"0\""));
        assert!(decoded.contains("Visible=\"no\""));

        let imported =
            parse_cdx_document(&source_cdx, Some("invisible text")).expect("CDX should import");
        let text = imported
            .scene_objects()
            .into_iter()
            .find(|object| object.object_type == "text")
            .expect("the invisible text is still an object");
        assert!(!text.visible);

        let exported = document_to_cdxml(&imported);
        assert!(exported.contains("UTF8Text=\"(20)\""));
        assert!(exported.contains("Visible=\"no\""));
        let reopened =
            parse_cdxml_document(&exported, Some("invisible text")).expect("CDXML should reopen");
        let reopened_text = reopened
            .scene_objects()
            .into_iter()
            .find(|object| object.object_type == "text")
            .expect("the invisible text survives export");
        assert!(!reopened_text.visible);
    }

    #[test]
    fn cdx_justification_enums_use_signed_single_byte_values() {
        for (name, encoded) in [
            ("Right", 0xff),
            ("Left", 0x00),
            ("Center", 0x01),
            ("Full", 0x02),
            ("Above", 0x03),
            ("Below", 0x04),
            ("Auto", 0x05),
            ("Best", 0x06),
        ] {
            let (tag, bytes) =
                encode_property("LabelJustification", name).expect("justification should encode");
            assert_eq!(tag, 0x0823);
            assert_eq!(bytes, vec![encoded], "{name}");
            let (_, decoded) =
                decode_property(tag, &bytes, None).expect("justification should decode");
            assert_eq!(decoded, name);
        }
    }

    #[test]
    fn cdx_label_display_and_alignment_use_single_byte_values() {
        for (property, expected_tag) in [("LabelDisplay", 0x0401), ("LabelAlignment", 0x0705)] {
            let (tag, bytes) = encode_property(property, "Right").expect("enum should encode");
            assert_eq!(tag, expected_tag);
            assert_eq!(bytes, vec![3]);
            let (_, decoded) = decode_property(tag, &bytes, None).expect("enum should decode");
            assert_eq!(decoded, "Right");
        }
    }

    #[test]
    fn cdx_open_save_stabilizes_label_layout_fields() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 80 40" BondLength="14.4" LabelFont="3" LabelSize="10">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 80 40">
    <fragment id="2" BoundingBox="0 0 80 40">
      <n id="3" p="30 20" NodeType="Nickname">
        <t id="4" p="30 24" BoundingBox="0 10 30 26" LabelJustification="Right" Justification="Right" LabelAlignment="Right" UTF8Text="C10H21">
          <s font="3" size="10" face="96" color="0">C10H21</s>
        </t>
      </n>
      <n id="5" p="48 20"/>
      <b id="6" B="3" E="5"/>
    </fragment>
  </page>
</CDXML>"#;
        let source = cdxml_to_cdx(cdxml).expect("source CDX should encode");
        let imported = parse_cdx_document(&source, Some("stable CDX")).expect("source CDX import");
        let first = document_to_cdx(&imported).expect("first CDX export");
        let reopened = parse_cdx_document(&first, Some("stable CDX")).expect("reopen CDX");
        let second = document_to_cdx(&reopened).expect("second CDX export");

        assert_eq!(
            second, first,
            "CDX must stabilize after the first ChemSema save"
        );
        let decoded = cdx_to_cdxml(&first).expect("saved CDX should decode");
        for expected in [
            "LabelJustification=\"Right\"",
            "Justification=\"Right\"",
            "LabelAlignment=\"Right\"",
        ] {
            assert!(decoded.contains(expected), "missing {expected}: {decoded}");
        }
    }

    #[test]
    fn cdx_right_aligned_chemical_label_stays_reversed_across_open_save() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 80 40" BondLength="14.4" LabelFont="3" LabelSize="10">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 80 40">
    <fragment id="2" BoundingBox="0 0 80 40">
      <n id="3" p="30 20" NodeType="Nickname">
        <t id="4" p="30 24" BoundingBox="0 10 30 26" LabelJustification="Right" Justification="Right" LabelAlignment="Right" UTF8Text="OCF3">
          <s font="3" size="10" face="96" color="0">OCF3</s>
        </t>
      </n>
      <n id="5" p="48 20"/>
      <b id="6" B="3" E="5"/>
    </fragment>
  </page>
</CDXML>"#;
        let source = cdxml_to_cdx(cdxml).expect("source CDX should encode");
        let imported =
            parse_cdx_document(&source, Some("right-aligned OCF3")).expect("source CDX import");
        let imported_label = imported
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.nodes.iter().find_map(|node| node.label.as_ref()))
            .expect("imported OCF3 label");
        assert_eq!(imported_label.source_text.as_deref(), Some("OCF3"));
        assert_eq!(imported_label.text, "F3CO");

        let first = document_to_cdx(&imported).expect("first CDX export");
        let reopened = parse_cdx_document(&first, Some("right-aligned OCF3")).expect("reopen CDX");
        let reopened_label = reopened
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.nodes.iter().find_map(|node| node.label.as_ref()))
            .expect("reopened OCF3 label");
        assert_eq!(reopened_label.source_text.as_deref(), Some("OCF3"));
        assert_eq!(reopened_label.text, "F3CO");

        let second = document_to_cdx(&reopened).expect("second CDX export");
        assert_eq!(second, first, "right-aligned OCF3 CDX must stabilize");
        let decoded = cdx_to_cdxml(&first).expect("saved CDX should decode");
        assert!(decoded.contains("LabelJustification=\"Right\""));
        assert!(decoded.contains("Justification=\"Right\""));
        assert!(decoded.contains("LabelAlignment=\"Right\""));
        assert!(
            !decoded.contains("LabelDisplay=\"Right\""),
            "alignment fields must not be promoted to a fixed LabelDisplay: {decoded}"
        );
    }

    #[test]
    fn cdx_right_aligned_hyphenated_label_token_stays_whole() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 80 40" BondLength="14.4" LabelFont="3" LabelSize="10">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 80 40">
    <fragment id="2" BoundingBox="0 0 80 40">
      <n id="3" p="30 20" NodeType="Nickname">
        <t id="4" p="30 24" BoundingBox="0 10 30 26" LabelJustification="Right" Justification="Right" LabelAlignment="Right" UTF8Text="2-Np">
          <s font="3" size="10" face="0" color="0">2-Np</s>
        </t>
      </n>
      <n id="5" p="48 20"/>
      <b id="6" B="3" E="5"/>
    </fragment>
  </page>
</CDXML>"#;
        let source = cdxml_to_cdx(cdxml).expect("source CDX should encode");
        let imported =
            parse_cdx_document(&source, Some("right-aligned 2-Np")).expect("source CDX import");
        let imported_label = imported
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.nodes.iter().find_map(|node| node.label.as_ref()))
            .expect("imported 2-Np label");
        assert_eq!(imported_label.source_text.as_deref(), Some("2-Np"));
        assert_eq!(imported_label.text, "2-Np");

        let first = document_to_cdx(&imported).expect("first CDX export");
        let reopened = parse_cdx_document(&first, Some("right-aligned 2-Np")).expect("reopen CDX");
        let reopened_label = reopened
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.nodes.iter().find_map(|node| node.label.as_ref()))
            .expect("reopened 2-Np label");
        assert_eq!(reopened_label.source_text.as_deref(), Some("2-Np"));
        assert_eq!(reopened_label.text, "2-Np");

        let second = document_to_cdx(&reopened).expect("second CDX export");
        assert_eq!(second, first, "right-aligned 2-Np CDX must stabilize");
    }

    #[test]
    fn cdx_inferred_centered_metal_label_keeps_vertical_anchor_and_stable_fields() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 80 40" BondLength="14.4" LabelFont="3" LabelSize="10" MarginWidth="1.6">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 80 40">
    <fragment id="2" BoundingBox="0 0 80 40">
      <n id="3" p="30 20" Element="46" NumHydrogens="0">
        <t id="4" p="30 23.9" BoundingBox="23.9 14.9 36.1 26.4" LabelJustification="Center" Justification="Center" LabelAlignment="Center" UTF8Text="Pd">
          <s font="3" size="10" face="96" color="0">Pd</s>
        </t>
      </n>
      <n id="5" p="44.4 20" Element="7" NumHydrogens="0">
        <t id="6" p="40.8 23.9" BoundingBox="40.8 15.7 48 24.6" LabelJustification="Left" UTF8Text="N">
          <s font="3" size="10" face="96" color="0">N</s>
        </t>
      </n>
      <b id="7" B="3" E="5"/>
    </fragment>
  </page>
</CDXML>"#;
        let source = cdxml_to_cdx(cdxml).expect("source CDX should encode");
        let imported =
            parse_cdx_document(&source, Some("inferred centered Pd")).expect("source CDX import");
        let imported_fragment = imported
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .expect("imported fragment");
        let imported_metal = imported_fragment
            .nodes
            .iter()
            .find(|node| node.element == "Pd")
            .expect("imported Pd node");
        let imported_label = imported_metal.label.as_ref().expect("imported Pd label");
        assert_eq!(imported_label.align.as_deref(), Some("center"));
        assert_eq!(imported_label.anchor.as_deref(), Some("middle"));
        assert_eq!(
            imported_label.layout.as_deref(),
            Some("attached-group-center")
        );
        assert_eq!(
            imported_label.meta.pointer("/import/cdxml/labelDisplay"),
            Some(&serde_json::Value::Null)
        );
        assert!(
            (imported_label.position.expect("Pd baseline")[1]
                - imported_metal.position[1]
                - 3.9)
                .abs()
                < 0.01,
            "inferred centered Pd baseline must use the ChemDraw 0.39 font-size anchor: node={imported_metal:?}"
        );

        let first = document_to_cdx(&imported).expect("first CDX export");
        let decoded = cdx_to_cdxml(&first).expect("saved CDX should decode");
        for expected in [
            "LabelJustification=\"Center\"",
            "Justification=\"Center\"",
            "LabelAlignment=\"Center\"",
        ] {
            assert!(decoded.contains(expected), "missing {expected}: {decoded}");
        }
        assert!(
            !decoded.contains("LabelDisplay=\"Center\""),
            "inferred center fields must not be promoted to LabelDisplay: {decoded}"
        );

        let reopened =
            parse_cdx_document(&first, Some("inferred centered Pd")).expect("reopen CDX");
        let reopened_fragment = reopened
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .expect("reopened fragment");
        let reopened_metal = reopened_fragment
            .nodes
            .iter()
            .find(|node| node.element == "Pd")
            .expect("reopened Pd node");
        let reopened_label = reopened_metal.label.as_ref().expect("reopened Pd label");
        assert!(
            (reopened_label.position.expect("reopened Pd baseline")[1]
                - reopened_metal.position[1]
                - 3.9)
                .abs()
                < 0.01
        );
        let second = document_to_cdx(&reopened).expect("second CDX export");
        assert_eq!(second, first, "inferred centered Pd CDX must stabilize");
    }

    #[test]
    fn cdx_internal_fragment_attachment_round_trips_stably() {
        let cdxml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<CDXML BoundingBox="0 0 80 40" BondLength="14.4" LabelFont="3" LabelSize="10" MarginWidth="1.6">
  <fonttable><font id="3" charset="iso-8859-1" name="Arial"/></fonttable>
  <page id="1" BoundingBox="0 0 80 40">
    <fragment id="2" BoundingBox="0 0 80 40">
      <n id="3" p="10 30" NodeType="Fragment">
        <t id="4" p="8 34" BoundingBox="8 22 62 36" LabelAlignment="Left" LabelJustification="Left" InterpretChemically="yes">
          <s font="3" size="10" face="0" color="0">(PhO)</s>
          <s font="3" size="10" face="96" color="0">2</s>
          <s font="3" size="10" face="0" color="0">POH</s>
        </t>
      </n>
      <n id="5" p="42 16" Element="8" NumHydrogens="0">
        <t id="6" p="38 20" BoundingBox="38 10 46 21"><s font="3" size="10" face="96" color="0">O</s></t>
      </n>
      <b id="7" B="3" BeginAttach="6" E="5" Order="2"/>
    </fragment>
  </page>
</CDXML>"#;
        let source = cdxml_to_cdx(cdxml).expect("source CDX should encode");
        let source_decoded = cdx_to_cdxml(&source).expect("source CDX should decode");
        assert!(
            source_decoded.contains("BeginAttach=\"6\""),
            "{source_decoded}"
        );
        let imported = parse_cdx_document(&source, Some("internal attachment"))
            .expect("source CDX should import");
        let imported_bond = imported
            .resources
            .values()
            .find_map(|resource| resource.data.as_fragment())
            .and_then(|fragment| fragment.bonds.first())
            .expect("imported bond");
        assert_eq!(
            imported_bond
                .meta
                .pointer("/endpointAttachments/begin/characterIndex")
                .and_then(serde_json::Value::as_u64),
            Some(6)
        );
        assert_eq!(
            imported_bond
                .meta
                .pointer("/endpointAttachments/begin/character"),
            Some(&serde_json::json!("P"))
        );

        let first = document_to_cdx(&imported).expect("first CDX export");
        let decoded = cdx_to_cdxml(&first).expect("saved CDX should decode");
        assert!(decoded.contains("BeginAttach=\"6\""), "{decoded}");
        let reopened = parse_cdx_document(&first, Some("internal attachment")).expect("reopen CDX");
        let second = document_to_cdx(&reopened).expect("second CDX export");
        assert_eq!(second, first, "internal attachment CDX must stabilize");
    }

    #[test]
    fn cdx_chain_angle_uses_readable_degrees_and_fixed_point_binary() {
        let encoded = encode_property("ChainAngle", "120").expect("chain angle should encode");
        assert_eq!(encoded.1, (120_i32 * 65536).to_le_bytes());
        let (_, decoded) =
            decode_property(encoded.0, &encoded.1, None).expect("chain angle should decode");
        assert_eq!(decoded, "120");
    }

    #[test]
    fn cdx_geometry_and_constraint_properties_use_the_official_tags_and_types() {
        for (name, value, tag, bytes) in [
            (
                "GeometricFeature",
                "PointFromPointNormalDistance",
                0x0B80,
                vec![3],
            ),
            (
                "RelationValue",
                "12.5",
                0x0B81,
                12.5_f64.to_le_bytes().to_vec(),
            ),
            (
                "BasisObjects",
                "17 23",
                0x0B82,
                [17_u32.to_le_bytes(), 23_u32.to_le_bytes()].concat(),
            ),
            ("ConstraintType", "Angle", 0x0B83, vec![2]),
        ] {
            let encoded = encode_property(name, value).expect("property should encode");
            assert_eq!(encoded, (tag, bytes.clone()), "{name}={value}");
            assert_eq!(
                decode_property(tag, &bytes, None),
                Some((name, value.to_string())),
                "{name}={value}"
            );
        }
        assert_eq!(
            encode_property("GeometricFeature", "3"),
            Some((0x0B80, vec![3]))
        );
        assert_eq!(
            encode_property("ConstraintType", "2"),
            Some((0x0B83, vec![2]))
        );

        assert_eq!(property_tag("ExternalConnectionID"), None);
        assert_eq!(property_tag("BracketedObjects"), None);
        assert_eq!(property_tag("RepeatPattern"), None);
    }

    #[test]
    fn cdx_arrow_properties_follow_chemdraws_binary_enums_and_units() {
        for (name, value, tag, bytes) in [
            ("ArrowheadHead", "None", 0x0A35, vec![0, 0]),
            ("ArrowheadHead", "Full", 0x0A35, vec![2, 0]),
            ("ArrowheadHead", "HalfLeft", 0x0A35, vec![3, 0]),
            ("ArrowheadHead", "HalfRight", 0x0A35, vec![4, 0]),
            ("ArrowheadTail", "Full", 0x0A36, vec![2, 0]),
            ("NoGo", "Cross", 0x0A3B, vec![2]),
            ("NoGo", "Hash", 0x0A3B, vec![3]),
            ("AngularSize", "90", 0x0A21, vec![0x84, 0x03]),
            ("CurveSpacing", "777", 0x0A38, vec![0x09, 0x03]),
        ] {
            let encoded = encode_property(name, value).expect("arrow property should encode");
            assert_eq!(encoded, (tag, bytes.clone()), "{name}={value}");
            assert_eq!(
                decode_property(tag, &bytes, None),
                Some((name, value.to_string())),
                "{name}={value}"
            );
        }

        assert_eq!(encode_property("Dipole", "yes"), Some((0x0A3A, Vec::new())));
        assert_eq!(
            decode_property(0x0A3A, &[], None),
            Some(("Dipole", "yes".to_string()))
        );
    }

    #[test]
    fn cdx_external_connection_types_cover_the_complete_chemdraw_enum() {
        for (value, name) in EXTERNAL_CONNECTION_TYPE {
            let encoded =
                encode_property("ExternalConnectionType", name).expect("type should encode");
            assert_eq!(encoded, (0x0440, vec![*value as u8]), "{name}");
            assert_eq!(
                decode_property(0x0440, &encoded.1, None),
                Some(("ExternalConnectionType", (*name).to_string())),
                "{name}"
            );
        }
    }

    #[test]
    fn cdx_legacy_arrow_type_preserves_base_type_and_modifiers() {
        let encoded = encode_property("ArrowType", "FullHead NoGo Dipole")
            .expect("legacy arrow flags should encode");
        assert_eq!(encoded, (0x0A02, vec![0xC2, 0x00]));
        assert_eq!(
            decode_property(encoded.0, &encoded.1, None),
            Some(("ArrowType", "FullHead NoGo Dipole".to_string()))
        );
        assert_eq!(
            decode_property(0x0A02, &[2], None),
            Some(("ArrowType", "FullHead".to_string())),
            "ChemDraw 8 wrote this INT16 property as a single byte"
        );
    }

    #[test]
    fn cdx_text_layout_properties_follow_the_official_tags_and_special_values() {
        for (name, value, tag, bytes, decoded) in [
            ("LineHeight", "variable", 0x0702, vec![0, 0], "variable"),
            ("LineHeight", "auto", 0x0702, vec![1, 0], "auto"),
            ("WordWrapWidth", "144", 0x0703, vec![144, 0], "144"),
            ("LabelLineHeight", "12", 0x0706, vec![240, 0], "12"),
            ("CaptionLineHeight", "8.25", 0x0707, vec![165, 0], "8.25"),
            ("CaptionLineHeight", "auto", 0x0707, vec![1, 0], "auto"),
            ("BondSpacing", "12.5", 0x0804, vec![125, 0], "12.5"),
            ("BondSpacingAbs", "1.25", 0x0822, vec![0, 64, 1, 0], "1.25"),
            ("Side", "left", 0x0825, vec![2, 0], "left"),
            ("BracketType", "Square", 0x0A06, vec![3, 0], "Square"),
            ("BracketType", "Round", 0x0A06, vec![5, 0], "Round"),
            (
                "OvalType",
                "Circle Shaded",
                0x0A04,
                vec![3, 0],
                "Circle Shaded",
            ),
            (
                "RectangleType",
                "RoundEdge Shadow",
                0x0A03,
                vec![3, 0],
                "RoundEdge Shadow",
            ),
            ("LineType", "Bold Dashed", 0x0A01, vec![3, 0], "Dashed Bold"),
            ("LipSize", "60", 0x0A22, vec![60, 0], "60"),
            ("PositioningType", "absolute", 0x0D06, vec![3], "absolute"),
            (
                "NodeType",
                "GenericNickname",
                0x0400,
                vec![7, 0],
                "GenericNickname",
            ),
        ] {
            let encoded = encode_property(name, value).expect("property should encode");
            assert_eq!(encoded.0, tag, "{name}");
            assert_eq!(encoded.1, bytes, "{name}");
            let (decoded_name, decoded_value) =
                decode_property(tag, &encoded.1, None).expect("property should decode");
            assert_eq!(decoded_name, name);
            assert_eq!(decoded_value, decoded);
        }

        let best = encode_property("LabelAlignment", "Best").expect("Best should encode");
        assert_eq!(best, (0x0705, vec![6]));
        assert_eq!(
            decode_property(best.0, &best.1, None),
            Some(("LabelAlignment", "Best".to_string()))
        );
    }

    #[test]
    fn chemdraw_8_one_byte_bracket_type_uses_the_documented_enum() {
        assert_eq!(
            decode_property(0x0A06, &[3], None),
            Some(("BracketType", "Square".to_string()))
        );
    }

    #[test]
    fn cdx_superseded_by_reads_the_legacy_alias_and_writes_the_official_tag() {
        let encoded = encode_property("SupersededBy", "203").expect("property should encode");
        assert_eq!(encoded, (0x0012, 203_u32.to_le_bytes().to_vec()));

        for tag in [0x0012, 0x0013] {
            assert_eq!(
                decode_property(tag, &203_u32.to_le_bytes(), None),
                Some(("SupersededBy", "203".to_string()))
            );
        }
    }

    #[test]
    fn implied_boolean_payload_overrides_presence_in_both_decode_paths() {
        // The empty legacy representation still means true. ChemDraw's
        // modern one-byte representation must preserve an explicit false.
        for (payload, expected) in [(vec![], "yes"), (vec![0], "no"), (vec![1], "yes")] {
            for tag in [0x0424, 0x0427, 0x0819, 0x0900, 0x0A39, 0x0A3A] {
                assert_eq!(decode_property(tag, &payload, None).unwrap().1, expected);
            }
            assert_eq!(
                decode_official_lexical("CDXBooleanImplied", &payload).unwrap(),
                expected
            );
            let mut bytes = CDX_HEADER.to_vec();
            write_u16(&mut bytes, 0x8000);
            write_u32(&mut bytes, 1);
            for tag in [0x0442, 0x0443] {
                write_u16(&mut bytes, tag);
                write_u16(&mut bytes, payload.len() as u16);
                bytes.extend_from_slice(&payload);
            }
            write_u16(&mut bytes, 0);
            let xml = cdx_to_cdxml(&bytes).unwrap();
            assert!(xml.contains(&format!("ShowTerminalCarbonLabels=\"{expected}\"")));
            assert!(xml.contains(&format!("ShowNonTerminalCarbonLabels=\"{expected}\"")));
        }
    }

    #[test]
    fn cdx_styled_unicode_uses_byte_offsets_and_unicode_mirror_styles() {
        let styled = crate::cdxml::parse_xml_tree(
            r#"<t><s font="3" size="10">Aα</s><s font="7" size="10" face="64">β</s><s font="3" size="10">Z</s></t>"#,
        ).unwrap();
        let payload = encode_cdx_string(&styled);
        // Header is count + three 10-byte runs; UTF-8 alpha occupies two bytes.
        assert_eq!(u16::from_le_bytes([payload[12], payload[13]]), 3);
        assert_eq!(u16::from_le_bytes([payload[22], payload[23]]), 5);
        let parsed = parse_cdx_string(&payload, None);
        assert_eq!(parsed.text, "AαβZ");
        assert_eq!(
            parsed.runs.iter().map(|r| r.start).collect::<Vec<_>>(),
            [0, 2, 3]
        );
        for unicode_first in [false, true] {
            let mut bytes = CDX_HEADER.to_vec();
            write_u16(&mut bytes, 0x8000);
            write_u32(&mut bytes, 1);
            write_u16(&mut bytes, 0x8006);
            write_u32(&mut bytes, 2);
            let legacy = encode_plain_cdx_string("legacy text");
            let entries = if unicode_first {
                [(0x0709, &payload), (0x0700, &legacy)]
            } else {
                [(0x0700, &legacy), (0x0709, &payload)]
            };
            for (tag, data) in entries {
                write_property(&mut bytes, tag, data);
            }
            write_u16(&mut bytes, 0);
            write_u16(&mut bytes, 0);
            let tree = CdxReader::new(&bytes).read().unwrap();
            assert_eq!(tree.children[0].text.as_deref(), Some("AαβZ"));
            let xml = CdxmlWriter::new().write(&tree);
            assert!(xml.contains(">Aα</s>"));
            assert!(xml.contains("face=\"64\" color=\"0\">β</s>"));
            assert!(xml.contains(">Z</s>"));
            assert!(!xml.contains("legacy text"));
        }
    }

    #[test]
    fn cdx_writer_keeps_styles_in_the_unicode_text_mirror() {
        let xml = r#"<CDXML><page id="1"><t id="2" UTF8Text="α2+"><s font="3" size="11" face="1">α</s><s font="3" size="11" face="32">2</s><s font="3" size="11" face="64">+</s></t></page></CDXML>"#;
        let bytes = cdxml_to_cdx(xml).unwrap();
        let root = CdxReader::new(&bytes).read().unwrap();
        let properties = &root.children[0].children[0].properties;
        let raw = |tag| {
            properties
                .iter()
                .find(|property| property.tag == tag)
                .unwrap()
        };
        assert_eq!(raw(0x0709).data, raw(0x0700).data);
        let unicode = parse_cdx_string(&raw(0x0709).data, None);
        assert_eq!(unicode.text, "α2+");
        assert_eq!(
            unicode.runs.iter().map(|run| run.face).collect::<Vec<_>>(),
            [1, 32, 64]
        );

        let different_text = xml.replace("UTF8Text=\"α2+\"", "UTF8Text=\"replacement\"");
        let bytes = cdxml_to_cdx(&different_text).unwrap();
        let root = CdxReader::new(&bytes).read().unwrap();
        let mirror = root.children[0].children[0]
            .properties
            .iter()
            .find(|property| property.tag == 0x0709)
            .unwrap();
        let unicode = parse_cdx_string(&mirror.data, None);
        assert_eq!(unicode.text, "replacement");
        assert!(unicode.runs.is_empty());
    }

    #[test]
    fn cdx_orbital_shading_and_fill_bits_match_chemdraw() {
        let bases = [
            "s",
            "oval",
            "lobe",
            "p",
            "hybridPlus",
            "hybridMinus",
            "dz2Plus",
            "dz2Minus",
            "dxy",
        ];
        for (shape, base) in bases.into_iter().enumerate() {
            for (bits, suffix) in [(0, ""), (0x100, "Shaded"), (0x200, "Filled")] {
                if bits == 0x100 && shape > 2 {
                    continue;
                }
                let name = format!("{base}{suffix}");
                let raw = ((shape as u16) | bits).to_le_bytes().to_vec();
                assert_eq!(decode_property(0x0A05, &raw, None).unwrap().1, name);
                assert_eq!(encode_property("OrbitalType", &name).unwrap().1, raw);
            }
        }
    }

    #[test]
    fn explicit_false_implied_boolean_survives_nested_override_roundtrip() {
        let xml = r#"<CDXML ShowTerminalCarbonLabels="yes"><page id="1"><fragment id="2"><n id="3" p="0 0" ShowTerminalCarbonLabels="no"/></fragment></page></CDXML>"#;
        let first = cdxml_to_cdx(xml).unwrap();
        let decoded = cdx_to_cdxml(&first).unwrap();
        assert!(decoded.contains("ShowTerminalCarbonLabels=\"yes\""));
        assert!(decoded.contains("ShowTerminalCarbonLabels=\"no\""));
        assert_eq!(
            cdx_to_cdxml(&cdxml_to_cdx(&decoded).unwrap()).unwrap(),
            decoded
        );
        assert_eq!(encode_property("Closed", "no").unwrap().1, vec![0]);
    }

    #[test]
    fn cdx_text_uses_utf8_when_valid_and_windows_1252_for_legacy_bytes() {
        assert_eq!(decode_text("11 °F".as_bytes(), None, None), "11 °F");
        assert_eq!(decode_text(b"11 \xB0F", None, None), "11 °F");
    }

    #[test]
    fn cdx_tlc_spot_extents_encode_fixed_point_only_once() {
        let xml = r#"<CDXML><page id="1" Width="120" Height="80">
          <tlcplate id="2"><tlclane id="3">
            <tlcspot id="4" Rf="0" Width="393216" Height="262144"/>
            <tlcspot id="5" Rf="1" Width="8" Height="5"/>
          </tlclane></tlcplate>
        </page></CDXML>"#;
        let bytes = cdxml_to_cdx(xml).unwrap();
        let returned = cdx_to_cdxml(&bytes).unwrap();
        let tree = crate::cdxml::parse_xml_tree(&returned).unwrap();
        let page = tree.direct_children("page").next().unwrap();
        assert_eq!(page.attr("Width"), Some("120"));
        assert_eq!(page.attr("Height"), Some("80"));
        let plate = page.direct_children("tlcplate").next().unwrap();
        let lane = plate.direct_children("tlclane").next().unwrap();
        let marks: Vec<_> = lane
            .direct_children("tlcspot")
            .map(|node| (node.attr("Rf"), node.attr("Width"), node.attr("Height")))
            .collect();
        assert_eq!(
            marks,
            vec![
                (Some("0"), Some("6"), Some("4")),
                (Some("1"), Some("8"), Some("5"))
            ]
        );
    }

    #[test]
    fn chemdraw_object_tags_override_the_shifted_static_registry() {
        assert_eq!(object_tag("geometry"), Some(0x801B));
        assert_eq!(object_tag("constraint"), Some(0x801C));
        assert_eq!(object_tag("tlcplate"), Some(0x801D));
        assert_eq!(object_tag("tlclane"), Some(0x801E));
        assert_eq!(object_tag("tlcspot"), Some(0x801F));
        assert_eq!(object_tag("chemicalproperty"), Some(0x8020));
        assert_eq!(object_tag("arrow"), Some(0x8021));
        assert_eq!(object_tag("border"), Some(0x801A));
        assert_eq!(legacy_chemsema_object_name(0x801A), Some("border"));
        assert_eq!(legacy_chemsema_object_name(0x8021), Some("arrow"));

        let chemdraw = r#"<CDXML CreationProgram="ChemSema" ModificationProgram="ChemSema/1.0.0-beta.1;cdx-tags=chemdraw"><geometry id="2" /></CDXML>"#;
        let chemdraw_tree = CdxReader::new(&cdxml_to_cdx(chemdraw).unwrap())
            .read()
            .unwrap();
        assert_eq!(chemdraw_tree.children[0].name, "geometry");

        let mut shifted_beta = CDX_HEADER.to_vec();
        write_u16(&mut shifted_beta, 0x8000);
        write_u32(&mut shifted_beta, 1);
        write_property(
            &mut shifted_beta,
            0x0006,
            &encode_plain_cdx_string("ChemSema/1.0.0-beta.1;cdx-tags=official"),
        );
        write_u16(&mut shifted_beta, 0x8027);
        write_u32(&mut shifted_beta, 2);
        write_u16(&mut shifted_beta, 0);
        write_u16(&mut shifted_beta, 0);
        write_u16(&mut shifted_beta, 0);
        assert_eq!(
            CdxReader::new(&shifted_beta).read().unwrap().children[0].name,
            "arrow"
        );
    }

    #[test]
    fn public_complex_cdx_types_follow_the_official_binary_layouts() {
        for (kind, lexical) in [
            ("CDXDate", "2026 7 23 9 30 45 125"),
            ("CDXElementList", "9 17 35"),
            ("CDXElementList", "NOT 9 17 35"),
            ("CDXObjectIDArrayWithCounts", "1 2 3 4"),
            ("CDXCurvePoints", "1 2 3 4"),
            ("CDXCurvePoints3D", "1 2 3 4 5 6"),
            ("CDXRepresentsProperty", "6 0x0421"),
            ("CDXGenericList", "R X A"),
            ("CDXGenericList", "NOT R X A"),
        ] {
            let bytes = encode_official_lexical(kind, lexical).expect("complex type encodes");
            assert_eq!(
                decode_official_lexical(kind, &bytes).as_deref(),
                Some(lexical),
                "{kind}"
            );
        }
        assert_eq!(
            encode_official_lexical("CDXElementList", "NOT 9 17 35").unwrap(),
            vec![0xFD, 0xFF, 9, 0, 17, 0, 35, 0]
        );
        assert_eq!(
            encode_official_lexical("CDXObjectIDArrayWithCounts", "1 2 3 4").unwrap()[..2],
            [4, 0]
        );
        assert_eq!(
            encode_official_lexical("CDXGenericList", "R X A").unwrap(),
            vec![3, 0, 3, 0, 0, 0, b'R', 3, 0, 0, 0, b'X', 3, 0, 0, 0, b'A']
        );
    }

    #[test]
    fn repeated_cdx_properties_keep_order_values_and_distinct_json_keys() {
        let mut cdx = CDX_HEADER.to_vec();
        write_u16(&mut cdx, 0x8000);
        write_u32(&mut cdx, 1);
        write_property(&mut cdx, 0x0A86, &1.25_f64.to_le_bytes());
        write_property(&mut cdx, 0x0A86, &2.5_f64.to_le_bytes());
        write_u16(&mut cdx, 0);
        write_u16(&mut cdx, 0);

        let document = parse_cdx_document(&cdx, Some("repeated")).unwrap();
        let properties = &document.interchange["cdx"].root.properties;
        assert_eq!(properties["Spectrum_DataPoint"].value, "1.25");
        assert_eq!(properties["Spectrum_DataPoint#2"].value, "2.5");
        assert_eq!(
            properties["Spectrum_DataPoint#2"].name,
            "Spectrum_DataPoint"
        );

        let saved = document_to_cdx(&document).unwrap();
        let reopened = parse_cdx_document(&saved, Some("repeated")).unwrap();
        let properties = &reopened.interchange["cdx"].root.properties;
        assert_eq!(properties["Spectrum_DataPoint"].value, "1.25");
        assert_eq!(properties["Spectrum_DataPoint#2"].value, "2.5");
    }

    #[test]
    fn unknown_cdx_objects_keep_their_position_tag_and_payload() {
        let mut cdx = CDX_HEADER.to_vec();
        write_u16(&mut cdx, 0x8000);
        write_u32(&mut cdx, 1);
        for (tag, id) in [(0x8002, 2), (0xC001, 3), (0x8001, 4)] {
            write_u16(&mut cdx, tag);
            write_u32(&mut cdx, id);
            if tag == 0xC001 {
                write_property(&mut cdx, 0x4001, &[1, 2, 3, 4]);
            }
            write_u16(&mut cdx, 0);
        }
        write_u16(&mut cdx, 0);
        write_u16(&mut cdx, 0);

        let document = parse_cdx_document(&cdx, Some("unknown object")).unwrap();
        let saved = document_to_cdx(&document).unwrap();
        let reopened = parse_cdx_document(&saved, Some("unknown object")).unwrap();
        let children: Vec<_> = reopened.interchange["cdx"]
            .root
            .children
            .iter()
            .filter(|child| {
                child
                    .format_tag
                    .as_deref()
                    .and_then(parse_hex_u16)
                    .is_some_and(is_object_tag)
            })
            .collect();
        assert_eq!(
            children
                .iter()
                .map(|child| child.name.as_str())
                .collect::<Vec<_>>(),
            vec!["group", "unknown", "page"]
        );
        assert_eq!(children[1].format_tag.as_deref(), Some("0xC001"));
        assert_eq!(
            children[1].properties["tag_4001"].raw_base64.as_deref(),
            Some("AQIDBA==")
        );
    }

    #[test]
    fn cdx_official_properties_and_objects_are_editable_and_lossless_in_ccjs() {
        let mut cdx = CDX_HEADER.to_vec();
        write_u16(&mut cdx, 0x8000);
        write_u32(&mut cdx, 1);
        write_property(&mut cdx, 0x000B, b"CAS-1");
        write_u16(&mut cdx, 0x800C);
        write_u32(&mut cdx, 2);
        write_property(&mut cdx, 0x000C, b"CAS");
        write_u16(&mut cdx, 0);
        write_u16(&mut cdx, 0);
        write_u16(&mut cdx, 0);

        let mut document = parse_cdx_document(&cdx, Some("registry")).expect("CDX parses");
        let source = document.interchange.get("cdx").expect("CDX tree");
        assert_eq!(source.root.properties["RegistryNumber"].value, "CAS-1");
        assert_eq!(source.root.children[0].name, "regnum");
        assert_eq!(
            source.root.children[0].properties["RegistryAuthority"].value,
            "CAS"
        );
        document
            .set_interchange_property("cdx", &[], "RegistryNumber", "CAS-2")
            .expect("public interchange edit API updates a CDX field");

        let saved = document_to_cdx(&document).expect("edited CDX saves");
        let reopened = CdxReader::new(&saved).read().expect("saved CDX reopens");
        assert_eq!(
            reopened.attrs.get("RegistryNumber").map(String::as_str),
            Some("CAS-2")
        );
        assert!(reopened.children.iter().any(|child| child.name == "regnum"));
    }
}

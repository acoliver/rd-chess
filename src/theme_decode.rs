use crate::Mesh;
use std::io::Cursor;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ThemeAssetError {
    #[error("invalid bundled CHM1 mesh: {0}")]
    Mesh(&'static str),
    #[error("invalid bundled theme PNG: {0}")]
    Png(#[from] png::DecodingError),
    #[error("bundled theme PNG must contain 8-bit RGB or RGBA pixels")]
    PngFormat,
}

pub(crate) fn mesh(bytes: &[u8]) -> Result<Mesh, ThemeAssetError> {
    let Some((header, data)) = bytes.split_first_chunk::<12>() else {
        return Err(ThemeAssetError::Mesh("short header"));
    };
    if &header[..4] != b"CHM1" {
        return Err(ThemeAssetError::Mesh("wrong magic"));
    }
    let points = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let count = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let vertex_bytes = u64::from(points) * 16;
    if points == 0
        || count == 0
        || count % 3 != 0
        || vertex_bytes + u64::from(count) * 4 != data.len() as u64
    {
        return Err(ThemeAssetError::Mesh("invalid vertex or index count"));
    }
    let (vertices, indices) = data.split_at(usize::try_from(vertex_bytes).unwrap());
    let mut mesh = Mesh {
        positions: Vec::with_capacity(points as usize),
        normals: Vec::with_capacity(points as usize),
        uvs: Vec::with_capacity(points as usize),
        indices: Vec::with_capacity(count as usize),
    };
    for vertex in vertices.chunks_exact(16) {
        let signed = |axis| f32::from(i16::from_le_bytes([vertex[axis], vertex[axis + 1]]));
        let uv = |axis| f32::from(u16::from_le_bytes([vertex[axis], vertex[axis + 1]])) / 65535.0;
        mesh.positions.push([signed(0), signed(2), signed(4)]);
        mesh.normals.push([
            signed(6) / 32767.0,
            signed(8) / 32767.0,
            signed(10) / 32767.0,
        ]);
        mesh.uvs.push([uv(12), uv(14)]);
    }
    for index in indices.chunks_exact(4) {
        let index = u32::from_le_bytes(index.try_into().unwrap());
        if index >= points {
            return Err(ThemeAssetError::Mesh("index out of bounds"));
        }
        mesh.indices.push(index);
    }
    Ok(mesh)
}

pub(crate) fn rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), ThemeAssetError> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info()?;
    let mut buffer = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or(ThemeAssetError::PngFormat)?
    ];
    let info = reader.next_frame(&mut buffer)?;
    buffer.truncate(info.buffer_size());
    let pixels = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => buffer,
        (png::ColorType::Rgb, png::BitDepth::Eight) => buffer
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return Err(ThemeAssetError::PngFormat),
    };
    Ok((info.width, info.height, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::AppearanceStyle;

    #[test]
    fn decodes_embedded_piece_geometry_and_rejects_out_of_range_indices() {
        for style in [AppearanceStyle::Walnut, AppearanceStyle::Porcelain] {
            for bytes in style.piece_meshes().unwrap() {
                let piece = mesh(bytes).unwrap();
                assert!((3000..=6000).contains(&(piece.indices.len() / 3)));
                assert!(piece.positions.iter().all(|p| p[2] >= 0.0));
                assert!(piece.positions.iter().any(|p| p[2] == 0.0));
            }
        }
        let mut invalid = AppearanceStyle::Walnut.piece_meshes().unwrap()[0].to_vec();
        let end = invalid.len();
        invalid[end - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            mesh(&invalid),
            Err(ThemeAssetError::Mesh("index out of bounds"))
        ));
    }

    #[test]
    fn decodes_board_atlases_as_opaque_rgba() {
        for style in [AppearanceStyle::Walnut, AppearanceStyle::Porcelain] {
            let (w, h, pixels) = rgba(style.board_atlas().unwrap()).unwrap();
            assert_eq!((w, h), (2048, 2048));
            assert_eq!(pixels.len(), w as usize * h as usize * 4);
            assert!(pixels.iter().skip(3).step_by(4).all(|&alpha| alpha == 255));
        }
    }
}

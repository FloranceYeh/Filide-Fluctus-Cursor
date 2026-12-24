use std::fs;
use std::path::Path;

use usvg::{Options, Tree};

use crate::PackError;

#[derive(Debug)]
pub struct LoadedSvg {
    pub width: f32,
    pub height: f32,
    pub tree: Tree,
}

pub fn load_svg_file(path: impl AsRef<Path>) -> Result<LoadedSvg, PackError> {
    let data = fs::read(path)?;
    let tree = Tree::from_data(&data, &Options::default())
        .map_err(|err| PackError::SvgParse(err.to_string()))?;
    let size = tree.size();
    Ok(LoadedSvg {
        width: size.width(),
        height: size.height(),
        tree,
    })
}

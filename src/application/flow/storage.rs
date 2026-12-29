//! Versioned UTF-8 documents. Histories, paths and UI state stay out of files.
use super::{invalid, ActionError, Digest, Flow, Hash, Path, PathBuf, Sha256, Tree};
use crate::application::codec;
use serde::{Deserialize, Serialize};
use std::io::Read;

const FORMAT: &str = "MiCoPi Flow";
const FILE_LIMIT: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    next_id: u32,
    nodes: Tree,
}

pub(super) fn check_path(path: &Path) -> Result<(), ActionError> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("micoflow"))
        || name.contains(':')
        || path.as_os_str().to_string_lossy().contains('\0')
    {
        return Err(invalid("Choose a regular .micoflow file."));
    }
    Ok(())
}

fn exists(path: &Path) -> Result<bool, ActionError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(invalid("Choose a regular .micoflow file.")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn read(path: &Path) -> Result<Vec<u8>, ActionError> {
    let mut bytes = vec![];
    std::fs::File::open(path)?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(invalid("Flow files must be at most 1 MiB."));
    }
    Ok(bytes)
}

pub(super) fn open(path: &Path) -> Result<Flow, ActionError> {
    check_path(path)?;
    if !exists(path)? {
        return Err(invalid("Flow file not found."));
    }
    let bytes = read(path)?;
    let file: File = serde_json::from_slice(&bytes).map_err(|_| invalid("Invalid Flow file."))?;
    if file.format != FORMAT || file.version != 1 {
        return Err(invalid("Unsupported Flow file version."));
    }
    file.nodes.validate(file.next_id).map_err(invalid)?;
    Ok(Flow::create(
        file.nodes,
        file.next_id,
        Some((path.to_owned(), Sha256::digest(&bytes).into())),
        true,
    ))
}

pub(super) fn save(
    flow: &Flow,
    path: &Path,
    overwrite: bool,
) -> Result<(PathBuf, Hash), ActionError> {
    check_path(path)?;
    let bytes = serde_json::to_vec_pretty(&File {
        format: FORMAT.into(),
        version: 1,
        next_id: flow.next_id,
        nodes: flow.tree.clone(),
    })?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(invalid("Flow files must be at most 1 MiB."));
    }
    let tracked = flow.file.as_ref().filter(|(p, _)| p == path);
    codec::write_sibling(path, &bytes, || {
        let present = exists(path)?;
        if present && codec::is_project(path)? {
            return Err(invalid("Flow cannot replace a Paint project."));
        }
        if !overwrite {
            if let Some((_, digest)) = tracked {
                if !present || Hash::from(Sha256::digest(read(path)?)) != *digest {
                    return Err(ActionError::new(
                        "flow_file_changed",
                        "The file changed on disk. Save As to keep both versions.",
                    ));
                }
            } else if present {
                return Err(ActionError::new(
                    "flow_file_exists",
                    "Choose a new name or confirm overwrite.",
                ));
            }
        }
        Ok(())
    })?;
    Ok((path.to_owned(), Sha256::digest(&bytes).into()))
}

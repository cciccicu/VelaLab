//! References in GMF are local to a single screen. Build a small index
//! first so forward references see edited controls. Decode only records
//! reachable from the displayed elements; editors leave unused data behind.
use super::*;
use std::collections::{HashMap, HashSet};

pub(super) struct Tables<'a> {
    elements: &'a [Element],
    pub props: HashMap<u32, &'a str>,
    pub slots: HashMap<u32, &'a str>,
    pub groups: HashMap<u32, &'a str>,
    pub changes: HashMap<u32, groups::Changes<'a>>,
    pub controls: HashMap<u32, &'a Element>,
    pub animations: Vec<&'a Element>,
    images: Option<HashSet<u32>>,
    lists: Option<HashSet<u32>>,
}

fn index<'a>(items: &'a [Extra], key: &str) -> Result<HashMap<u32, &'a str>> {
    let mut map = HashMap::new();
    for e in items {
        ensure!(
            map.insert(e.idx, e.raw.as_str()).is_none(),
            "重复的 {key} 索引 {}",
            e.idx
        );
    }
    Ok(map)
}

impl<'a> Tables<'a> {
    pub fn new(
        elements: &'a [Element],
        props: &'a [Extra],
        slots: &'a [Extra],
        groups: &'a [Extra],
    ) -> Result<Self> {
        let mut tables = Self {
            elements,
            props: index(props, "extraProp7")?,
            slots: index(slots, "extraProp8")?,
            groups: index(groups, "extraProp9")?,
            changes: HashMap::new(),
            controls: HashMap::new(),
            animations: vec![],
            images: None,
            lists: None,
        };
        for el in elements {
            if let Some(i) = el.prop7_index {
                ensure!(
                    tables.controls.insert(i, el).is_none(),
                    "prop7Index={i} 匹配多个控件"
                );
            }
            if let Some(i) = el.prop9_index {
                if let Some(raw) = el.prop9_raw.as_ref().or(el.jump_raw.as_ref()) {
                    tables.add_group(i, raw)?;
                }
                if matches!(el.control, Control::Image { .. }) {
                    tables
                        .changes
                        .entry(i)
                        .or_default()
                        .merge(groups::Changes::from_element(el)?, i)?;
                }
            }
            match &el.control {
                Control::Animation { .. } => tables.animations.push(el),
                Control::Editable {
                    editable_configs, ..
                } => {
                    for item in editable_configs {
                        ensure!(
                            item.kind.as_deref().is_none_or(|s| s == "editableTargets"),
                            "editableConfigs[{}] 暂不支持此类资源",
                            item.idx
                        );
                        tables.add_group(item.idx, &item.raw)?;
                        if let Some(children) = item.target_pairs.as_deref() {
                            tables.changes.entry(item.idx).or_default().merge(
                                groups::Changes {
                                    members: Some(children),
                                    ..Default::default()
                                },
                                item.idx,
                            )?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(tables)
    }

    // Mi8WfBinTool exports a choice both under editableConfigs and in
    // extraProp9. Only an identical duplicate is unambiguous.
    fn add_group(&mut self, i: u32, raw: &'a str) -> Result<()> {
        if let Some(prev) = self.groups.insert(i, raw) {
            ensure!(
                raw.eq_ignore_ascii_case(prev),
                "prop9Index={i} 的分组记录冲突"
            );
        }
        Ok(())
    }
    pub fn declared(mut self, images: Option<&[u32]>, lists: Option<&[u32]>) -> Self {
        self.images = images.map(|ids| ids.iter().copied().collect());
        self.lists = lists.map(|ids| ids.iter().copied().collect());
        self
    }
    pub fn import(self, dir: &str, res: &mut Resources<'_>, page: &mut Page) -> Result<()> {
        let mut reader = Reader {
            dir,
            res,
            page,
            tables: &self,
            stack: vec![],
            frames: HashMap::new(),
            names: None,
            groups: 0,
        };
        for (i, el) in self.elements.iter().enumerate() {
            let loc = Location::item(format!(
                "wfDef.json {} 第 {} 个控件 ({}, {})",
                reader.page.theme.name,
                i + 1,
                el.x,
                el.y
            ));
            let widget = reader.element(el, loc.clone()).context(loc)?;
            reader.page.widgets.push(widget);
        }
        Ok(())
    }
}

pub(super) struct Reader<'a, 'fs> {
    pub dir: &'a str,
    pub res: &'a mut Resources<'fs>,
    pub page: &'a mut Page,
    pub tables: &'a Tables<'a>,
    pub stack: Vec<u32>,
    frames: HashMap<u32, Vec<ImageRef>>,
    names: Option<FrameNames>,
    pub groups: usize,
}

pub(super) fn bytes(raw: &str, length: Option<usize>, limit: usize) -> Result<Vec<u8>> {
    let len = raw.len() / 2;
    ensure!(
        len <= limit && raw.len().is_multiple_of(2) && raw.bytes().all(|b| b.is_ascii_hexdigit()),
        "无效的十六进制记录（上限 {limit} 字节）"
    );
    if let Some(n) = length {
        ensure!(n == len, "声明需要 {n} 字节，实际 {len} 字节");
    }
    (0..raw.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&raw[i..i + 2], 16)?))
        .collect()
}
pub(super) fn index_of(id: u32, table: u32) -> Result<u32> {
    ensure!(
        id >> 24 == table,
        "需要第 {table} 表的引用，收到 0x{id:08x}"
    );
    Ok(id & 0xffffff)
}

impl Reader<'_, '_> {
    pub fn image(&mut self, id: u32) -> Result<ImageRef> {
        let i = index_of(id, 2)?;
        ensure!(
            self.tables.images.as_ref().is_none_or(|s| s.contains(&i)),
            "imageDefs 缺少图片 {i}"
        );
        self.res.image(self.dir, &format!("image_{i:04}"))
    }
    pub fn atlas(&mut self, id: u32) -> Result<&[ImageRef]> {
        let i = index_of(id, 3)?;
        ensure!(
            self.tables.lists.as_ref().is_none_or(|s| s.contains(&i)),
            "imageListDefs 缺少图集 {i}"
        );
        if let std::collections::hash_map::Entry::Vacant(slot) = self.frames.entry(i) {
            if self.names.is_none() {
                self.names = Some(frame_names(&assets::resolve(self.res.root, self.dir)?)?);
            }
            let mut frames = self
                .names
                .as_mut()
                .and_then(|m| m.remove(&i))
                .unwrap_or_default();
            frames.sort_unstable();
            ensure!((1..=255).contains(&frames.len()), "图集 {i} 应有 1..255 帧");
            let mut files = Vec::with_capacity(frames.len());
            for (want, (got, file)) in frames.into_iter().enumerate() {
                ensure!(want == got, "图集 {i} 帧号不连续，缺少第 {want} 帧");
                files.push(self.res.image(self.dir, &file)?);
            }
            slot.insert(files);
        }
        Ok(&self.frames[&i])
    }
}

type FrameNames = HashMap<u32, Vec<(usize, String)>>;
fn frame_names(dir: &Path) -> Result<FrameNames> {
    let mut map = FrameNames::new();
    for entry in std::fs::read_dir(dir)? {
        let Ok(name) = entry?.file_name().into_string() else {
            continue;
        };
        if !crate::picture::is_image_path(Path::new(&name)) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let Some((list, n)) = Path::new(&lower)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(|s| s.strip_prefix("imagelist_"))
            .and_then(|s| s.split_once('_'))
        else {
            continue;
        };
        if list.len() >= 4
            && n.len() == 4
            && list.bytes().chain(n.bytes()).all(|v| v.is_ascii_digit())
            && let Ok(i) = list.parse()
        {
            map.entry(i).or_default().push((n.parse()?, name));
        }
    }
    Ok(map)
}

//! 基于 `html5ever`（`Cargo.lock` 既有依赖）的轻量 Arena DOM 与 Markdown / Block 转换器。

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use html5ever::{
    Attribute, ExpandedName, QualName, parse_document,
    tendril::{StrTendril, TendrilSink},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeSink},
};
use markup5ever::{local_name, ns};

use crate::domain::reading::ArticleBlockKind;

pub type NodeId = usize;

#[derive(Debug, Clone)]
pub enum NodeKind {
    Document,
    Text(String),
    Comment,
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone)]
pub struct DomNode {
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

/// 无 `Rc<RefCell>` 循环引用的轻量 Arena HTML5 DOM。
#[derive(Debug)]
pub struct ArenaDom {
    nodes: RefCell<Vec<DomNode>>,
    document: NodeId,
    quirks: RefCell<QuirksMode>,
    /// 记录节点上内部附加属性（如 `data-atlas-image-id` / `data-atlas-image-placeholder`）
    extra_attrs: RefCell<HashMap<(NodeId, String), String>>,
}

impl ArenaDom {
    pub fn parse(html: &str) -> Self {
        let dom = Self {
            nodes: RefCell::new(vec![DomNode {
                kind: NodeKind::Document,
                parent: None,
                children: Vec::new(),
            }]),
            document: 0,
            quirks: RefCell::new(QuirksMode::NoQuirks),
            extra_attrs: RefCell::new(HashMap::new()),
        };
        parse_document(&dom, Default::default()).one(html);
        dom
    }

    pub fn document(&self) -> NodeId {
        self.document
    }

    pub fn tag(&self, id: NodeId) -> Option<String> {
        let nodes = self.nodes.borrow();
        match &nodes.get(id)?.kind {
            NodeKind::Element { tag, .. } => Some(tag.clone()),
            _ => None,
        }
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        if let Some(val) = self
            .extra_attrs
            .borrow()
            .get(&(id, name.to_ascii_lowercase()))
        {
            return Some(val.clone());
        }
        let nodes = self.nodes.borrow();
        match &nodes.get(id)?.kind {
            NodeKind::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone()),
            _ => None,
        }
    }

    pub fn set_attr(&self, id: NodeId, name: &str, value: String) {
        self.extra_attrs
            .borrow_mut()
            .insert((id, name.to_ascii_lowercase()), value);
    }

    pub fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes
            .borrow()
            .get(id)
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.borrow().get(id)?.parent
    }

    pub fn text_of(&self, id: NodeId) -> Option<String> {
        match &self.nodes.borrow().get(id)?.kind {
            NodeKind::Text(s) => Some(s.clone()),
            _ => None,
        }
    }

    pub fn has_class(&self, id: NodeId, class_name: &str) -> bool {
        self.attr(id, "class")
            .is_some_and(|c| c.split_whitespace().any(|tok| tok == class_name))
    }

    pub fn find_by_id(&self, target_id: &str) -> Option<NodeId> {
        self.walk_find(self.document, &|id| {
            self.attr(id, "id").is_some_and(|v| v == target_id)
        })
    }

    pub fn find_all<F>(&self, root: NodeId, pred: &F) -> Vec<NodeId>
    where
        F: Fn(NodeId) -> bool,
    {
        let mut out = Vec::new();
        self.collect_walk(root, pred, &mut out);
        out
    }

    fn walk_find<F>(&self, cur: NodeId, pred: &F) -> Option<NodeId>
    where
        F: Fn(NodeId) -> bool,
    {
        if pred(cur) {
            return Some(cur);
        }
        for child in self.children(cur) {
            if let Some(found) = self.walk_find(child, pred) {
                return Some(found);
            }
        }
        None
    }

    fn collect_walk<F>(&self, cur: NodeId, pred: &F, out: &mut Vec<NodeId>)
    where
        F: Fn(NodeId) -> bool,
    {
        if pred(cur) {
            out.push(cur);
        }
        for child in self.children(cur) {
            self.collect_walk(child, pred, out);
        }
    }

    pub fn has_ancestor_tag(&self, id: NodeId, tags: &[&str]) -> bool {
        let mut cur = self.parent(id);
        while let Some(p) = cur {
            if let Some(tag) = self.tag(p)
                && tags.iter().any(|t| *t == tag)
            {
                return true;
            }
            cur = self.parent(p);
        }
        false
    }

    /// 计算可读文本（跳过噪声节点）。
    pub fn clean_text(&self, root: NodeId, skip: &HashSet<NodeId>) -> String {
        let mut out = String::new();
        self.collect_text(root, skip, &mut out);
        out
    }

    fn collect_text(&self, id: NodeId, skip: &HashSet<NodeId>, out: &mut String) {
        if skip.contains(&id) {
            return;
        }
        if let Some(tag) = self.tag(id)
            && matches!(tag.as_str(), "script" | "style" | "noscript" | "iframe")
        {
            return;
        }
        if let Some(t) = self.text_of(id) {
            out.push_str(&t);
            return;
        }
        for child in self.children(id) {
            self.collect_text(child, skip, out);
        }
    }

    pub fn link_text_len(&self, root: NodeId, skip: &HashSet<NodeId>) -> usize {
        let mut total = 0;
        let anchors = self.find_all(root, &|id| {
            !skip.contains(&id) && self.tag(id).as_deref() == Some("a")
        });
        for a in anchors {
            total += self
                .clean_text(a, skip)
                .chars()
                .filter(|c| !c.is_whitespace())
                .count();
        }
        total
    }

    fn push_node(&self, kind: NodeKind) -> NodeId {
        let mut nodes = self.nodes.borrow_mut();
        let id = nodes.len();
        nodes.push(DomNode {
            kind,
            parent: None,
            children: Vec::new(),
        });
        id
    }

    fn attach(&self, parent: NodeId, child: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(old_parent) = nodes[child].parent {
            nodes[old_parent].children.retain(|&c| c != child);
        }
        nodes[child].parent = Some(parent);
        nodes[parent].children.push(child);
    }

    fn attach_before(&self, sibling: NodeId, new_node: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        let Some(parent) = nodes[sibling].parent else {
            return;
        };
        if let Some(old_parent) = nodes[new_node].parent {
            nodes[old_parent].children.retain(|&c| c != new_node);
        }
        nodes[new_node].parent = Some(parent);
        if let Some(pos) = nodes[parent].children.iter().position(|&c| c == sibling) {
            nodes[parent].children.insert(pos, new_node);
        } else {
            nodes[parent].children.push(new_node);
        }
    }

    fn detach(&self, child: NodeId) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(parent) = nodes[child].parent.take() {
            nodes[parent].children.retain(|&c| c != child);
        }
    }
}

impl TreeSink for &ArenaDom {
    type Handle = NodeId;
    type Output = ();
    type ElemName<'a>
        = ExpandedName<'a>
    where
        Self: 'a;

    fn finish(self) -> Self::Output {}

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Self::Handle {
        self.document
    }

    fn elem_name<'a>(&'a self, target: &'a Self::Handle) -> Self::ElemName<'a> {
        static HTML_NS: LazyLock<markup5ever::Namespace> = LazyLock::new(|| ns!(html));
        let tag = self.tag(*target).unwrap_or_default();
        ExpandedName {
            ns: &HTML_NS,
            local: static_html_local(&tag),
        }
    }

    fn create_element(
        &self,
        name: QualName,
        attrs: Vec<Attribute>,
        _flags: ElementFlags,
    ) -> Self::Handle {
        let tag = AsRef::<str>::as_ref(&name.local).to_ascii_lowercase();
        let pairs = attrs
            .into_iter()
            .map(|a| {
                (
                    AsRef::<str>::as_ref(&a.name.local).to_ascii_lowercase(),
                    a.value.to_string(),
                )
            })
            .collect();
        self.push_node(NodeKind::Element { tag, attrs: pairs })
    }

    fn create_comment(&self, _text: StrTendril) -> Self::Handle {
        self.push_node(NodeKind::Comment)
    }

    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> Self::Handle {
        self.push_node(NodeKind::Comment)
    }

    fn append(&self, parent: &Self::Handle, child: NodeOrText<Self::Handle>) {
        match child {
            NodeOrText::AppendNode(id) => self.attach(*parent, id),
            NodeOrText::AppendText(t) => {
                let s = t.to_string();
                let mut nodes = self.nodes.borrow_mut();
                if let Some(&last_id) = nodes[*parent].children.last()
                    && let NodeKind::Text(ref mut prev) = nodes[last_id].kind
                {
                    prev.push_str(&s);
                    return;
                }
                drop(nodes);
                let tid = self.push_node(NodeKind::Text(s));
                self.attach(*parent, tid);
            }
        }
    }

    fn append_based_on_parent_node(
        &self,
        element: &Self::Handle,
        prev_element: &Self::Handle,
        child: NodeOrText<Self::Handle>,
    ) {
        if self.parent(*element).is_some() {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
    }

    fn append_doctype_to_document(
        &self,
        _name: StrTendril,
        _public_id: StrTendril,
        _system_id: StrTendril,
    ) {
    }

    fn get_template_contents(&self, target: &Self::Handle) -> Self::Handle {
        *target
    }

    fn same_node(&self, x: &Self::Handle, y: &Self::Handle) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, mode: QuirksMode) {
        *self.quirks.borrow_mut() = mode;
    }

    fn append_before_sibling(&self, sibling: &Self::Handle, new_node: NodeOrText<Self::Handle>) {
        match new_node {
            NodeOrText::AppendNode(id) => self.attach_before(*sibling, id),
            NodeOrText::AppendText(t) => {
                let tid = self.push_node(NodeKind::Text(t.to_string()));
                self.attach_before(*sibling, tid);
            }
        }
    }

    fn add_attrs_if_missing(&self, target: &Self::Handle, attrs: Vec<Attribute>) {
        let mut nodes = self.nodes.borrow_mut();
        if let NodeKind::Element {
            attrs: ref mut existing,
            ..
        } = nodes[*target].kind
        {
            for attr in attrs {
                let k = AsRef::<str>::as_ref(&attr.name.local).to_ascii_lowercase();
                if !existing.iter().any(|(ek, _)| ek == &k) {
                    existing.push((k, attr.value.to_string()));
                }
            }
        }
    }

    fn remove_from_parent(&self, target: &Self::Handle) {
        self.detach(*target);
    }

    fn reparent_children(&self, node: &Self::Handle, new_parent: &Self::Handle) {
        let children = self.children(*node);
        for c in children {
            self.attach(*new_parent, c);
        }
    }
}

fn static_html_local(tag: &str) -> &'static markup5ever::LocalName {
    macro_rules! static_match {
        ($tag:expr; $($name:tt => $id:ident),+ $(,)?) => {{
            $(
                static $id: LazyLock<markup5ever::LocalName> =
                    LazyLock::new(|| local_name!($name));
            )+
            match $tag {
                $($name => &$id,)+
                _ => &DIV,
            }
        }};
    }
    static_match!(tag;
        "html" => HTML, "head" => HEAD, "body" => BODY, "title" => TITLE,
        "meta" => META, "link" => LINK, "style" => STYLE, "script" => SCRIPT,
        "noscript" => NOSCRIPT, "template" => TEMPLATE, "header" => HEADER,
        "footer" => FOOTER, "nav" => NAV, "aside" => ASIDE, "main" => MAIN,
        "article" => ARTICLE, "section" => SECTION, "div" => DIV, "span" => SPAN,
        "p" => P, "br" => BR, "hr" => HR,
        "h1" => H1, "h2" => H2, "h3" => H3, "h4" => H4, "h5" => H5, "h6" => H6,
        "ul" => UL, "ol" => OL, "li" => LI, "dl" => DL, "dt" => DT, "dd" => DD,
        "blockquote" => BLOCKQUOTE, "pre" => PRE, "code" => CODE,
        "a" => A, "img" => IMG, "figure" => FIGURE, "figcaption" => FIGCAPTION,
        "strong" => STRONG, "b" => B, "em" => EM, "i" => I, "u" => U, "s" => S,
        "del" => DEL, "ins" => INS, "sub" => SUB, "sup" => SUP, "small" => SMALL,
        "mark" => MARK, "table" => TABLE, "caption" => CAPTION,
        "colgroup" => COLGROUP, "col" => COL, "thead" => THEAD, "tbody" => TBODY,
        "tfoot" => TFOOT, "tr" => TR, "th" => TH, "td" => TD,
        "form" => FORM, "button" => BUTTON, "input" => INPUT, "select" => SELECT,
        "option" => OPTION, "textarea" => TEXTAREA, "label" => LABEL,
        "iframe" => IFRAME, "svg" => SVG, "math" => MATH, "time" => TIME,
        "picture" => PICTURE, "source" => SOURCE,
    )
}

/// 抽取的稳定片段（`block_0001` 起）。
#[derive(Debug, Clone)]
pub struct ExtractedBlock {
    pub block_id: String,
    pub seq: u32,
    pub kind: ArticleBlockKind,
    pub text: String,
}

/// 依据 DOM 树抽取可引用原文片段（对齐 InsightLens `extractBlocks`）。
pub fn extract_blocks(dom: &ArenaDom, root: NodeId, skip: &HashSet<NodeId>) -> Vec<ExtractedBlock> {
    let mut blocks = Vec::new();
    walk_blocks(dom, root, skip, &mut blocks);
    blocks
}

fn push_block(blocks: &mut Vec<ExtractedBlock>, kind: ArticleBlockKind, raw: &str) {
    let text = raw.trim();
    if text.is_empty() {
        return;
    }
    let seq = (blocks.len() + 1) as u32;
    blocks.push(ExtractedBlock {
        block_id: format!("block_{seq:04}"),
        seq,
        kind,
        text: text.to_owned(),
    });
}

fn walk_blocks(
    dom: &ArenaDom,
    node: NodeId,
    skip: &HashSet<NodeId>,
    blocks: &mut Vec<ExtractedBlock>,
) {
    if skip.contains(&node) {
        return;
    }
    if let Some(text) = dom.text_of(node) {
        push_block(blocks, ArticleBlockKind::Paragraph, &text);
        return;
    }
    let Some(tag) = dom.tag(node) else {
        for child in dom.children(node) {
            walk_blocks(dom, child, skip, blocks);
        }
        return;
    };
    if matches!(tag.as_str(), "script" | "style" | "noscript" | "iframe") {
        return;
    }
    match tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            push_block(
                blocks,
                ArticleBlockKind::Heading,
                &dom.clean_text(node, skip),
            );
        }
        "pre" => {
            push_block(blocks, ArticleBlockKind::Code, &dom.clean_text(node, skip));
        }
        "table" => {
            let md = table_to_markdown(dom, node, skip);
            push_block(blocks, ArticleBlockKind::Table, &md);
        }
        "p" | "li" | "blockquote" => {
            let text = dom.clean_text(node, skip);
            push_block(blocks, ArticleBlockKind::Paragraph, &text);
            // 仍检查内部嵌图
            for img in dom.find_all(node, &|id| dom.tag(id).as_deref() == Some("img")) {
                if let Some(img_id) = dom.attr(img, "data-atlas-image-id") {
                    let alt = dom.attr(img, "alt").unwrap_or_default();
                    let label = if alt.trim().is_empty() {
                        format!("图片 {img_id}")
                    } else {
                        format!("图片 {img_id} {}", alt.trim())
                    };
                    push_block(blocks, ArticleBlockKind::Image, &label);
                }
            }
        }
        "img" => {
            if let Some(img_id) = dom.attr(node, "data-atlas-image-id") {
                let alt = dom.attr(node, "alt").unwrap_or_default();
                let label = if alt.trim().is_empty() {
                    format!("图片 {img_id}")
                } else {
                    format!("图片 {img_id} {}", alt.trim())
                };
                push_block(blocks, ArticleBlockKind::Image, &label);
            }
        }
        _ => {
            for child in dom.children(node) {
                walk_blocks(dom, child, skip, blocks);
            }
        }
    }
}

/// 将清洗后的正文 DOM 渲染为干净的 GFM Markdown。
pub fn dom_to_markdown(
    dom: &ArenaDom,
    root: NodeId,
    skip: &HashSet<NodeId>,
    base_url: &str,
) -> String {
    let mut out = String::new();
    render_block_children(dom, root, skip, base_url, &mut out, 0);
    collapse_blank_lines(&out)
}

fn render_block_children(
    dom: &ArenaDom,
    parent: NodeId,
    skip: &HashSet<NodeId>,
    base_url: &str,
    out: &mut String,
    list_depth: usize,
) {
    for child in dom.children(parent) {
        if skip.contains(&child) {
            continue;
        }
        if let Some(text) = dom.text_of(child) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                out.push_str(trimmed);
                out.push_str("\n\n");
            }
            continue;
        }
        let Some(tag) = dom.tag(child) else {
            continue;
        };
        if matches!(tag.as_str(), "script" | "style" | "noscript" | "iframe") {
            continue;
        }
        match tag.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = tag[1..].parse::<usize>().unwrap_or(2).clamp(1, 6);
                let inner = render_inline_children(dom, child, skip, base_url);
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    out.push_str(&"#".repeat(level));
                    out.push(' ');
                    out.push_str(trimmed);
                    out.push_str("\n\n");
                }
            }
            "p" => {
                let inner = render_inline_children(dom, child, skip, base_url);
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    out.push_str(trimmed);
                    out.push_str("\n\n");
                }
            }
            "pre" => {
                let lang = detect_code_lang(dom, child);
                let code = dom.clean_text(child, skip);
                if !code.trim().is_empty() {
                    out.push_str("```");
                    out.push_str(&lang);
                    out.push('\n');
                    out.push_str(code.trim_matches('\n'));
                    out.push_str("\n```\n\n");
                }
            }
            "blockquote" => {
                let mut inner = String::new();
                render_block_children(dom, child, skip, base_url, &mut inner, list_depth);
                let body = collapse_blank_lines(&inner);
                if !body.is_empty() {
                    for line in body.lines() {
                        out.push_str("> ");
                        out.push_str(line);
                        out.push('\n');
                    }
                    out.push('\n');
                }
            }
            "ul" | "ol" => {
                let ordered = tag == "ol";
                let mut idx = 1usize;
                for li in dom.children(child) {
                    if skip.contains(&li) || dom.tag(li).as_deref() != Some("li") {
                        continue;
                    }
                    let indent = "  ".repeat(list_depth);
                    let marker = if ordered {
                        format!("{idx}. ")
                    } else {
                        "- ".to_owned()
                    };
                    idx += 1;
                    let text = render_inline_children(dom, li, skip, base_url);
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        out.push_str(&indent);
                        out.push_str(&marker);
                        out.push_str(trimmed);
                        out.push('\n');
                    }
                    // 子列表缩进输出
                    for sub in dom.children(li) {
                        if matches!(dom.tag(sub).as_deref(), Some("ul" | "ol")) {
                            render_block_children(dom, sub, skip, base_url, out, list_depth + 1);
                        }
                    }
                }
                if list_depth == 0 {
                    out.push('\n');
                }
            }
            "table" => {
                let md = table_to_markdown(dom, child, skip);
                if !md.is_empty() {
                    out.push_str(&md);
                    out.push_str("\n\n");
                }
            }
            "hr" => out.push_str("---\n\n"),
            "img" => {
                let rendered = render_img_markdown(dom, child);
                if !rendered.is_empty() {
                    out.push_str(&rendered);
                    out.push_str("\n\n");
                }
            }
            _ => render_block_children(dom, child, skip, base_url, out, list_depth),
        }
    }
}

fn render_inline_children(
    dom: &ArenaDom,
    parent: NodeId,
    skip: &HashSet<NodeId>,
    base_url: &str,
) -> String {
    let mut out = String::new();
    for child in dom.children(parent) {
        if skip.contains(&child) {
            continue;
        }
        if let Some(text) = dom.text_of(child) {
            out.push_str(&text.replace('\r', ""));
            continue;
        }
        let Some(tag) = dom.tag(child) else {
            continue;
        };
        if matches!(
            tag.as_str(),
            "script" | "style" | "noscript" | "iframe" | "ul" | "ol"
        ) {
            continue;
        }
        match tag.as_str() {
            "br" => out.push('\n'),
            "strong" | "b" => {
                let inner = render_inline_children(dom, child, skip, base_url);
                let t = inner.trim();
                if !t.is_empty() {
                    out.push_str("**");
                    out.push_str(t);
                    out.push_str("**");
                }
            }
            "em" | "i" => {
                let inner = render_inline_children(dom, child, skip, base_url);
                let t = inner.trim();
                if !t.is_empty() {
                    out.push('*');
                    out.push_str(t);
                    out.push('*');
                }
            }
            "code" => {
                let inner = dom.clean_text(child, skip);
                if !inner.is_empty() {
                    out.push('`');
                    out.push_str(&inner.replace('`', "\\`"));
                    out.push('`');
                }
            }
            "a" => {
                let label = render_inline_children(dom, child, skip, base_url);
                let href = dom.attr(child, "href").unwrap_or_default();
                let resolved = url::Url::parse(base_url)
                    .ok()
                    .and_then(|base| base.join(href.trim()).ok())
                    .filter(|u| matches!(u.scheme(), "http" | "https"))
                    .map(|u| u.to_string());
                match (label.trim().is_empty(), resolved) {
                    (false, Some(link)) => {
                        out.push('[');
                        out.push_str(label.trim());
                        out.push_str("](");
                        out.push_str(&link);
                        out.push(')');
                    }
                    _ => out.push_str(&label),
                }
            }
            "img" => out.push_str(&render_img_markdown(dom, child)),
            _ => out.push_str(&render_inline_children(dom, child, skip, base_url)),
        }
    }
    out
}

fn render_img_markdown(dom: &ArenaDom, node: NodeId) -> String {
    if let Some(placeholder) = dom.attr(node, "data-atlas-image-placeholder") {
        return placeholder;
    }
    if let Some(rel_path) = dom.attr(node, "data-atlas-image-rel") {
        let alt = dom.attr(node, "alt").unwrap_or_default();
        return format!("![{}]({rel_path})", alt.trim().replace(']', "\\]"));
    }
    String::new()
}

fn detect_code_lang(dom: &ArenaDom, pre: NodeId) -> String {
    let mut candidates = vec![pre];
    candidates.extend(dom.find_all(pre, &|id| dom.tag(id).as_deref() == Some("code")));
    for id in candidates {
        if let Some(cls) = dom.attr(id, "class") {
            for tok in cls.split_whitespace() {
                if let Some(lang) = tok
                    .strip_prefix("language-")
                    .or_else(|| tok.strip_prefix("lang-"))
                {
                    let clean: String = lang
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#'))
                        .collect();
                    if !clean.is_empty() {
                        return clean;
                    }
                }
            }
        }
    }
    String::new()
}

fn table_to_markdown(dom: &ArenaDom, table: NodeId, skip: &HashSet<NodeId>) -> String {
    let rows = dom.find_all(table, &|id| {
        !skip.contains(&id) && dom.tag(id).as_deref() == Some("tr")
    });
    let mut matrix: Vec<Vec<String>> = Vec::new();
    for tr in rows {
        let cells: Vec<String> = dom
            .children(tr)
            .into_iter()
            .filter(|&c| !skip.contains(&c) && matches!(dom.tag(c).as_deref(), Some("th" | "td")))
            .map(|c| {
                dom.clean_text(c, skip)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .replace('|', "\\|")
            })
            .collect();
        if !cells.is_empty() {
            matrix.push(cells);
        }
    }
    if matrix.is_empty() {
        return String::new();
    }
    let width = matrix.iter().map(Vec::len).max().unwrap_or(0);
    let mut lines = Vec::with_capacity(matrix.len() + 1);
    for (idx, mut row) in matrix.into_iter().enumerate() {
        row.resize(width, String::new());
        lines.push(format!("| {} |", row.join(" | ")));
        if idx == 0 {
            lines.push(format!("| {} |", vec!["---"; width].join(" | ")));
        }
    }
    lines.join("\n")
}

fn collapse_blank_lines(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut blank_run = 0usize;
    for line in input.lines() {
        let trimmed_end = line.trim_end();
        if trimmed_end.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(trimmed_end);
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

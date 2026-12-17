#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_css(self) -> String {
        if self.a == 255 {
            format!("rgb({}, {}, {})", self.r, self.g, self.b)
        } else {
            let alpha = f64::from(self.a) / 255.0;
            format!("rgba({}, {}, {}, {:.3})", self.r, self.g, self.b, alpha)
        }
    }

    /// Relative luminance in [0.0, 1.0] for dark/light contrast adjustments.
    pub fn luminance(self) -> f64 {
        let r = f64::from(self.r) / 255.0;
        let g = f64::from(self.g) / 255.0;
        let b = f64::from(self.b) / 255.0;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontFamily {
    Serif,
    SansSerif,
    Monospace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CssLength {
    Px(f64),
    Em(f64),
    Rem(f64),
    Percent(f64),
}

impl CssLength {
    pub fn resolve_px(self, parent_font_px: f64, root_font_px: f64, percent_base: f64) -> f64 {
        match self {
            CssLength::Px(v) => v,
            CssLength::Em(v) => v * parent_font_px,
            CssLength::Rem(v) => v * root_font_px,
            CssLength::Percent(v) => (v / 100.0) * percent_base,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeLengths {
    pub top: CssLength,
    pub right: CssLength,
    pub bottom: CssLength,
    pub left: CssLength,
}

impl EdgeLengths {
    pub const fn zero() -> Self {
        Self {
            top: CssLength::Px(0.0),
            right: CssLength::Px(0.0),
            bottom: CssLength::Px(0.0),
            left: CssLength::Px(0.0),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeclarationBlock {
    pub hidden: Option<bool>,
    pub display_block: Option<bool>,
    pub font_size: Option<CssLength>,
    pub font_weight_bold: Option<bool>,
    pub font_style_italic: Option<bool>,
    pub font_family: Option<FontFamily>,
    pub text_align: Option<TextAlign>,
    pub text_indent: Option<CssLength>,
    pub text_transform: Option<TextTransform>,
    pub underline: Option<bool>,
    pub strikethrough: Option<bool>,
    pub color: Option<RgbaColor>,
    pub background_color: Option<RgbaColor>,
    pub line_height: Option<LineHeightSpec>,
    pub width: Option<CssLength>,
    pub max_width: Option<CssLength>,
    pub margin_top: Option<CssLength>,
    pub margin_right: Option<CssLength>,
    pub margin_bottom: Option<CssLength>,
    pub margin_left: Option<CssLength>,
    pub margin_left_auto: Option<bool>,
    pub margin_right_auto: Option<bool>,
    pub padding_top: Option<CssLength>,
    pub padding_right: Option<CssLength>,
    pub padding_bottom: Option<CssLength>,
    pub padding_left: Option<CssLength>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineHeightSpec {
    Multiplier(f64),
    Length(CssLength),
}

/// Inheritable + box style specification computed at parse time and resolved at layout time.
#[derive(Debug, Clone)]
pub struct StyleSpec {
    pub hidden: bool,
    pub display_block: bool,
    pub font_scale: f64,
    pub bold: bool,
    pub italic: bool,
    pub font_family: FontFamily,
    pub text_align: TextAlign,
    pub text_indent: CssLength,
    pub text_transform: TextTransform,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: Option<RgbaColor>,
    pub background_color: Option<RgbaColor>,
    pub line_height: LineHeightSpec,
    pub width: Option<CssLength>,
    pub max_width: Option<CssLength>,
    pub margin: EdgeLengths,
    pub margin_left_auto: bool,
    pub margin_right_auto: bool,
    pub padding: EdgeLengths,
}

impl StyleSpec {
    pub fn default_root() -> Self {
        Self {
            hidden: false,
            display_block: false,
            font_scale: 1.0,
            bold: false,
            italic: false,
            font_family: FontFamily::Serif,
            text_align: TextAlign::Left,
            text_indent: CssLength::Px(0.0),
            text_transform: TextTransform::None,
            underline: false,
            strikethrough: false,
            color: None,
            background_color: None,
            line_height: LineHeightSpec::Multiplier(1.55),
            width: None,
            max_width: None,
            margin: EdgeLengths::zero(),
            margin_left_auto: false,
            margin_right_auto: false,
            padding: EdgeLengths::zero(),
        }
    }

    /// Creates an inherited child style (inheriting text properties, resetting box properties).
    pub fn inherit_from(&self) -> Self {
        Self {
            hidden: self.hidden,
            display_block: false,
            font_scale: self.font_scale,
            bold: self.bold,
            italic: self.italic,
            font_family: self.font_family,
            text_align: self.text_align,
            text_indent: self.text_indent,
            text_transform: self.text_transform,
            underline: self.underline,
            strikethrough: self.strikethrough,
            color: self.color,
            background_color: None,
            line_height: self.line_height,
            width: None,
            max_width: None,
            margin: EdgeLengths::zero(),
            margin_left_auto: false,
            margin_right_auto: false,
            padding: EdgeLengths::zero(),
        }
    }

    /// Applies element-level defaults before CSS cascade.
    pub fn with_element_defaults(mut self, tag: &str) -> Self {
        match tag {
            "h1" => {
                self.font_scale = 2.0;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.line_height = LineHeightSpec::Multiplier(1.25);
                self.margin.top = CssLength::Em(0.8);
                self.margin.bottom = CssLength::Em(0.45);
            }
            "h2" => {
                self.font_scale = 1.55;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.line_height = LineHeightSpec::Multiplier(1.3);
                self.margin.top = CssLength::Em(0.75);
                self.margin.bottom = CssLength::Em(0.4);
            }
            "h3" => {
                self.font_scale = 1.3;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.line_height = LineHeightSpec::Multiplier(1.35);
                self.margin.top = CssLength::Em(0.65);
                self.margin.bottom = CssLength::Em(0.35);
            }
            "h4" => {
                self.font_scale = 1.15;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.line_height = LineHeightSpec::Multiplier(1.4);
                self.margin.top = CssLength::Em(0.55);
                self.margin.bottom = CssLength::Em(0.3);
            }
            "h5" => {
                self.font_scale = 1.0;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.5);
                self.margin.bottom = CssLength::Em(0.25);
            }
            "h6" => {
                self.font_scale = 0.9;
                self.bold = true;
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.45);
                self.margin.bottom = CssLength::Em(0.25);
            }
            "p" => {
                self.margin.bottom = CssLength::Em(0.7);
            }
            "blockquote" => {
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.75);
                self.margin.bottom = CssLength::Em(0.75);
                self.margin.left = CssLength::Em(1.2);
                self.margin.right = CssLength::Em(0.8);
                self.padding.left = CssLength::Em(0.9);
                self.padding.top = CssLength::Em(0.35);
                self.padding.bottom = CssLength::Em(0.35);
            }
            "ul" | "ol" => {
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.4);
                self.margin.bottom = CssLength::Em(0.75);
                self.padding.left = CssLength::Em(1.6);
            }
            "li" => {
                self.text_indent = CssLength::Px(0.0);
                self.margin.bottom = CssLength::Em(0.35);
            }
            "dl" => {
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.4);
                self.margin.bottom = CssLength::Em(0.6);
            }
            "dt" => {
                self.bold = true;
                self.margin.top = CssLength::Em(0.4);
                self.margin.bottom = CssLength::Em(0.15);
            }
            "dd" => {
                self.margin.left = CssLength::Em(1.4);
                self.margin.bottom = CssLength::Em(0.35);
            }
            "hr" => {
                self.margin.top = CssLength::Em(0.9);
                self.margin.bottom = CssLength::Em(0.9);
            }
            "img" => {
                self.text_align = TextAlign::Center;
            }
            "pre" => {
                self.font_family = FontFamily::Monospace;
                self.font_scale = (self.font_scale * 0.9).clamp(0.65, 2.0);
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.6);
                self.margin.bottom = CssLength::Em(0.6);
                self.padding.top = CssLength::Em(0.5);
                self.padding.bottom = CssLength::Em(0.5);
                self.padding.left = CssLength::Em(0.75);
                self.padding.right = CssLength::Em(0.75);
            }
            "code" | "tt" | "kbd" | "samp" => {
                self.font_family = FontFamily::Monospace;
                self.font_scale = (self.font_scale * 0.92).clamp(0.65, 2.5);
            }
            "strong" | "b" => {
                self.bold = true;
            }
            "em" | "i" | "cite" | "dfn" | "var" => {
                self.italic = true;
            }
            "u" | "ins" => {
                self.underline = true;
            }
            "s" | "strike" | "del" => {
                self.strikethrough = true;
            }
            "small" | "sup" | "sub" => {
                self.font_scale = (self.font_scale * 0.85).clamp(0.55, 3.0);
            }
            "table" => {
                self.text_indent = CssLength::Px(0.0);
                self.margin.top = CssLength::Em(0.6);
                self.margin.bottom = CssLength::Em(0.6);
            }
            "tr" => {
                self.margin.bottom = CssLength::Em(0.25);
            }
            "td" => {
                self.padding.left = CssLength::Em(0.35);
                self.padding.right = CssLength::Em(0.35);
                self.margin.bottom = CssLength::Em(0.2);
            }
            "th" => {
                self.bold = true;
                self.padding.left = CssLength::Em(0.35);
                self.padding.right = CssLength::Em(0.35);
                self.margin.bottom = CssLength::Em(0.2);
            }
            _ => {}
        }
        self
    }

    pub fn apply_declaration_block(&mut self, decl: &DeclarationBlock, parent_scale: f64) {
        if let Some(h) = decl.hidden {
            self.hidden = h;
        }
        if let Some(db) = decl.display_block {
            self.display_block = db;
        }
        if let Some(len) = decl.font_size {
            self.font_scale = match len {
                CssLength::Em(v) => (parent_scale * v).clamp(0.4, 4.0),
                CssLength::Rem(v) => v.clamp(0.4, 4.0),
                CssLength::Percent(p) => (parent_scale * (p / 100.0)).clamp(0.4, 4.0),
                CssLength::Px(px) => (px / 16.0).clamp(0.4, 4.0),
            };
        }
        if let Some(b) = decl.font_weight_bold {
            self.bold = b;
        }
        if let Some(i) = decl.font_style_italic {
            self.italic = i;
        }
        if let Some(ff) = decl.font_family {
            self.font_family = ff;
        }
        if let Some(align) = decl.text_align {
            self.text_align = align;
        }
        if let Some(ti) = decl.text_indent {
            self.text_indent = ti;
        }
        if let Some(tt) = decl.text_transform {
            self.text_transform = tt;
        }
        if let Some(u) = decl.underline {
            self.underline = u;
        }
        if let Some(s) = decl.strikethrough {
            self.strikethrough = s;
        }
        if let Some(c) = decl.color {
            self.color = Some(c);
        }
        if let Some(bg) = decl.background_color {
            self.background_color = Some(bg);
        }
        if let Some(lh) = decl.line_height {
            self.line_height = lh;
        }
        if let Some(w) = decl.width {
            self.width = Some(w);
        }
        if let Some(mw) = decl.max_width {
            self.max_width = Some(mw);
        }
        if let Some(v) = decl.margin_top {
            self.margin.top = v;
        }
        if let Some(v) = decl.margin_right {
            self.margin.right = v;
        }
        if let Some(v) = decl.margin_bottom {
            self.margin.bottom = v;
        }
        if let Some(v) = decl.margin_left {
            self.margin.left = v;
        }
        if let Some(v) = decl.margin_left_auto {
            self.margin_left_auto = v;
        }
        if let Some(v) = decl.margin_right_auto {
            self.margin_right_auto = v;
        }
        if let Some(v) = decl.padding_top {
            self.padding.top = v;
        }
        if let Some(v) = decl.padding_right {
            self.padding.right = v;
        }
        if let Some(v) = decl.padding_bottom {
            self.padding.bottom = v;
        }
        if let Some(v) = decl.padding_left {
            self.padding.left = v;
        }
    }
}

#[derive(Debug, Clone)]
pub struct ElementKey {
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttrOp {
    Present,
    Exact,
    ContainsWord,
}

#[derive(Debug, Clone)]
pub struct AttrSelector {
    pub name: String,
    pub op: AttrOp,
    pub value: String,
}

impl AttrSelector {
    pub fn matches(&self, attrs: &[(String, String)]) -> bool {
        for (k, v) in attrs {
            if k.eq_ignore_ascii_case(&self.name) {
                return match self.op {
                    AttrOp::Present => true,
                    AttrOp::Exact => v == &self.value,
                    AttrOp::ContainsWord => v.split_whitespace().any(|w| w == self.value),
                };
            }
        }
        false
    }
}

#[derive(Debug, Clone)]
pub struct SimpleSelector {
    pub tag: Option<String>,
    pub classes: Vec<String>,
    pub id: Option<String>,
    pub attr: Option<AttrSelector>,
}

impl SimpleSelector {
    pub fn specificity(&self) -> (u16, u16, u16) {
        (
            u16::from(self.id.is_some()),
            self.classes.len() as u16 + u16::from(self.attr.is_some()),
            u16::from(self.tag.is_some()),
        )
    }

    pub fn matches(&self, el: &ElementKey) -> bool {
        if let Some(ref req_tag) = self.tag {
            if !req_tag.eq_ignore_ascii_case(&el.tag) {
                return false;
            }
        }
        if let Some(ref req_id) = self.id {
            if el.id.as_deref() != Some(req_id.as_str()) {
                return false;
            }
        }
        for req_cls in &self.classes {
            if !el.classes.iter().any(|c| c == req_cls) {
                return false;
            }
        }
        if let Some(ref req_attr) = self.attr {
            if !req_attr.matches(&el.attrs) {
                return false;
            }
        }
        self.tag.is_some()
            || !self.classes.is_empty()
            || self.id.is_some()
            || self.attr.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    Descendant,
    Child,
}

#[derive(Debug, Clone)]
pub struct SelectorChain {
    /// Ordered left-to-right; each non-last item has combinator linking to the next item.
    pub parts: Vec<(SimpleSelector, Option<Combinator>)>,
}

impl SelectorChain {
    pub fn specificity(&self) -> (u16, u16, u16) {
        let mut a = 0;
        let mut b = 0;
        let mut c = 0;
        for (sel, _) in &self.parts {
            let (sa, sb, sc) = sel.specificity();
            a += sa;
            b += sb;
            c += sc;
        }
        (a, b, c)
    }

    pub fn matches(&self, ancestors: &[ElementKey], current: &ElementKey) -> bool {
        let Some((last_sel, _)) = self.parts.last() else {
            return false;
        };
        if !last_sel.matches(current) {
            return false;
        }
        if self.parts.len() == 1 {
            return true;
        }

        // Match remaining parts right-to-left against `ancestors`.
        let mut anc_idx = ancestors.len();
        let mut part_idx = self.parts.len() - 1;
        while part_idx > 0 {
            let (ref prev_sel, comb) = self.parts[part_idx - 1];
            let combinator = comb.unwrap_or(Combinator::Descendant);
            match combinator {
                Combinator::Child => {
                    if anc_idx == 0 {
                        return false;
                    }
                    anc_idx -= 1;
                    if !prev_sel.matches(&ancestors[anc_idx]) {
                        return false;
                    }
                }
                Combinator::Descendant => {
                    let mut found = false;
                    while anc_idx > 0 {
                        anc_idx -= 1;
                        if prev_sel.matches(&ancestors[anc_idx]) {
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return false;
                    }
                }
            }
            part_idx -= 1;
        }

        true
    }
}

#[derive(Debug, Clone)]
pub struct StyleRule {
    pub selector: SelectorChain,
    pub declarations: DeclarationBlock,
    pub order: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Stylesheet {
    pub rules: Vec<StyleRule>,
}

/// Extracts `@import "..."` or `@import url(...)` paths from CSS text.
pub fn extract_css_imports(css_text: &str) -> Vec<String> {
    let stripped = strip_css_comments(css_text);
    let mut imports = Vec::new();
    for line in stripped.split(';') {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("@import") {
            let orig_rest = trimmed[trimmed.len() - rest.len()..].trim();
            let candidate = if let Some(inner) = orig_rest
                .strip_prefix("url(")
                .or_else(|| orig_rest.strip_prefix("URL("))
                .and_then(|s| s.split(')').next())
            {
                inner.trim()
            } else {
                orig_rest.split_whitespace().next().unwrap_or("")
            };
            let unquoted = candidate.trim_matches(|c| c == '"' || c == '\'');
            if !unquoted.is_empty() && !unquoted.starts_with("http:") && !unquoted.starts_with("https:") {
                imports.push(unquoted.to_string());
            }
        }
    }
    imports
}

impl Stylesheet {
    pub fn parse(css_text: &str) -> Self {
        let stripped = strip_css_comments(css_text);
        let mut rules = Vec::new();
        let mut order = 0usize;

        let chars = stripped.as_bytes();
        let mut i = 0;
        while i < chars.len() {
            while i < chars.len() && chars[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= chars.len() {
                break;
            }

            // Skip @rules cleanly.
            if chars[i] == b'@' {
                let mut depth = 0usize;
                while i < chars.len() {
                    if chars[i] == b'{' {
                        depth += 1;
                    } else if chars[i] == b'}' {
                        if depth <= 1 {
                            i += 1;
                            break;
                        }
                        depth -= 1;
                    } else if chars[i] == b';' && depth == 0 {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }

            let sel_start = i;
            while i < chars.len() && chars[i] != b'{' {
                i += 1;
            }
            if i >= chars.len() {
                break;
            }
            let selector_str = &stripped[sel_start..i];
            i += 1; // skip '{'

            let decl_start = i;
            let mut brace_depth = 1usize;
            while i < chars.len() && brace_depth > 0 {
                if chars[i] == b'{' {
                    brace_depth += 1;
                } else if chars[i] == b'}' {
                    brace_depth -= 1;
                    if brace_depth == 0 {
                        break;
                    }
                }
                i += 1;
            }
            let decl_str = &stripped[decl_start..i.min(stripped.len())];
            if i < chars.len() && chars[i] == b'}' {
                i += 1;
            }

            let declarations = parse_declaration_block(decl_str);
            for raw_sel in selector_str.split(',') {
                if let Some(selector) = parse_selector_chain(raw_sel) {
                    rules.push(StyleRule {
                        selector,
                        declarations: declarations.clone(),
                        order,
                    });
                    order += 1;
                }
            }
        }

        Self { rules }
    }

    pub fn merge(&mut self, other: Stylesheet) {
        let base_order = self.rules.len();
        for mut rule in other.rules {
            rule.order += base_order;
            self.rules.push(rule);
        }
    }

    /// Resolves matching stylesheet rules + inline style onto a base `StyleSpec`.
    pub fn compute_style(
        &self,
        parent: &StyleSpec,
        ancestors: &[ElementKey],
        current: &ElementKey,
        inline_style: Option<&str>,
    ) -> StyleSpec {
        let mut spec = parent.inherit_from().with_element_defaults(&current.tag);

        let mut matched: Vec<&StyleRule> = self
            .rules
            .iter()
            .filter(|r| r.selector.matches(ancestors, current))
            .collect();
        matched.sort_by_key(|r| (r.selector.specificity(), r.order));

        for rule in matched {
            spec.apply_declaration_block(&rule.declarations, parent.font_scale);
        }

        if let Some(inline) = inline_style {
            let decl = parse_declaration_block(inline);
            spec.apply_declaration_block(&decl, parent.font_scale);
        }

        spec
    }
}

fn parse_selector_chain(raw: &str) -> Option<SelectorChain> {
    let normalized = raw.replace('>', " > ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    let mut parts: Vec<(SimpleSelector, Option<Combinator>)> = Vec::new();
    let mut pending_comb = Combinator::Descendant;

    for tok in tokens {
        if tok == ">" {
            pending_comb = Combinator::Child;
            continue;
        }
        if tok == "+" || tok == "~" {
            // Unsupported sibling combinators: skip rule conservatively instead of mis-matching globally.
            return None;
        }
        let sel = parse_simple_selector(tok)?;
        if let Some(prev) = parts.last_mut() {
            prev.1 = Some(pending_comb);
        }
        parts.push((sel, None));
        pending_comb = Combinator::Descendant;
    }

    if parts.is_empty() {
        None
    } else {
        Some(SelectorChain { parts })
    }
}

fn parse_simple_selector(token: &str) -> Option<SimpleSelector> {
    let token = token.trim();
    if token.is_empty() || token == "*" {
        return None;
    }

    let (base_part, attr) = if let Some(start) = token.find('[') {
        let end = token.rfind(']')?;
        if end <= start {
            return None;
        }
        let attr_inner = &token[start + 1..end];
        (&token[..start], Some(parse_attr_selector(attr_inner)?))
    } else {
        (token, None)
    };

    if base_part.contains(':') {
        return None;
    }

    let mut tag: Option<String> = None;
    let mut classes: Vec<String> = Vec::new();
    let mut id: Option<String> = None;

    // Split tag, #id, and .class1.class2
    let mut buf = String::new();
    let mut mode = 't'; // 't' = tag, '#' = id, '.' = class
    for ch in base_part.chars() {
        if ch == '#' || ch == '.' {
            if !buf.is_empty() {
                match mode {
                    't' => tag = Some(std::mem::take(&mut buf)),
                    '#' => id = Some(std::mem::take(&mut buf)),
                    '.' => classes.push(std::mem::take(&mut buf)),
                    _ => {}
                }
            }
            mode = ch;
        } else {
            buf.push(ch);
        }
    }
    if !buf.is_empty() {
        match mode {
            't' => tag = Some(buf),
            '#' => id = Some(buf),
            '.' => classes.push(buf),
            _ => {}
        }
    }

    if tag.is_none() && classes.is_empty() && id.is_none() && attr.is_none() {
        None
    } else {
        Some(SimpleSelector {
            tag,
            classes,
            id,
            attr,
        })
    }
}

fn parse_attr_selector(inner: &str) -> Option<AttrSelector> {
    let trimmed = inner.trim();
    let (raw_name, op, raw_val) = if let Some((n, v)) = trimmed.split_once("~=") {
        (n, AttrOp::ContainsWord, v)
    } else if let Some((n, v)) = trimmed.split_once('=') {
        (n, AttrOp::Exact, v)
    } else {
        (trimmed, AttrOp::Present, "")
    };

    // Strip optional namespace prefix like `epub|type` -> `type`
    let local_name = raw_name
        .trim()
        .rsplit('|')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if local_name.is_empty() {
        return None;
    }

    let value = raw_val
        .trim()
        .trim_matches(|c| c == '\'' || c == '"')
        .to_string();

    Some(AttrSelector {
        name: local_name,
        op,
        value,
    })
}

pub fn parse_declaration_block(input: &str) -> DeclarationBlock {
    let mut block = DeclarationBlock::default();

    for decl in input.split(';') {
        let Some((prop_raw, val_raw)) = decl.split_once(':') else {
            continue;
        };
        let prop = prop_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim().trim_end_matches("!important").trim();
        if val.is_empty() {
            continue;
        }

        match prop.as_str() {
            "display" => {
                if val.eq_ignore_ascii_case("none") {
                    block.hidden = Some(true);
                } else {
                    block.hidden = Some(false);
                    if val.eq_ignore_ascii_case("block") || val.eq_ignore_ascii_case("list-item") {
                        block.display_block = Some(true);
                    } else if val.eq_ignore_ascii_case("inline") {
                        block.display_block = Some(false);
                    }
                }
            }
            "visibility" => {
                if val.eq_ignore_ascii_case("hidden") || val.eq_ignore_ascii_case("collapse") {
                    block.hidden = Some(true);
                } else if val.eq_ignore_ascii_case("visible") {
                    block.hidden = Some(false);
                }
            }
            "font-size" => {
                block.font_size = parse_font_size(val);
            }
            "font-weight" => {
                block.font_weight_bold = parse_font_weight(val);
            }
            "font-style" => {
                let lower = val.to_ascii_lowercase();
                if lower == "italic" || lower == "oblique" {
                    block.font_style_italic = Some(true);
                } else if lower == "normal" {
                    block.font_style_italic = Some(false);
                }
            }
            "font-family" => {
                let lower = val.to_ascii_lowercase();
                if lower.contains("mono") || lower.contains("courier") || lower.contains("consolas") {
                    block.font_family = Some(FontFamily::Monospace);
                } else if lower.contains("sans-serif")
                    || lower.contains("arial")
                    || lower.contains("helvetica")
                    || lower.contains("verdana")
                {
                    block.font_family = Some(FontFamily::SansSerif);
                } else if lower.contains("serif")
                    || lower.contains("georgia")
                    || lower.contains("times")
                    || lower.contains("garamond")
                {
                    block.font_family = Some(FontFamily::Serif);
                }
            }
            "text-align" => {
                block.text_align = match val.to_ascii_lowercase().as_str() {
                    "left" | "start" => Some(TextAlign::Left),
                    "center" => Some(TextAlign::Center),
                    "right" | "end" => Some(TextAlign::Right),
                    "justify" => Some(TextAlign::Justify),
                    _ => None,
                };
            }
            "text-indent" => {
                block.text_indent = parse_length(val);
            }
            "text-transform" => {
                block.text_transform = match val.to_ascii_lowercase().as_str() {
                    "uppercase" => Some(TextTransform::Uppercase),
                    "lowercase" => Some(TextTransform::Lowercase),
                    "capitalize" => Some(TextTransform::Capitalize),
                    "none" => Some(TextTransform::None),
                    _ => None,
                };
            }
            "text-decoration" | "text-decoration-line" => {
                let lower = val.to_ascii_lowercase();
                if lower.contains("none") {
                    block.underline = Some(false);
                    block.strikethrough = Some(false);
                } else {
                    if lower.contains("underline") {
                        block.underline = Some(true);
                    }
                    if lower.contains("line-through") {
                        block.strikethrough = Some(true);
                    }
                }
            }
            "color" => {
                block.color = parse_color(val);
            }
            "background-color" | "background" => {
                for tok in val.split_whitespace() {
                    if let Some(c) = parse_color(tok) {
                        block.background_color = Some(c);
                        break;
                    }
                }
            }
            "line-height" => {
                block.line_height = parse_line_height(val);
            }
            "width" => {
                block.width = parse_length(val);
            }
            "max-width" => {
                block.max_width = parse_length(val);
            }
            "margin" => {
                if let Some((t, r, b, l, r_auto, l_auto)) = parse_four_sides_margin(val) {
                    block.margin_top = Some(t);
                    block.margin_right = Some(r);
                    block.margin_bottom = Some(b);
                    block.margin_left = Some(l);
                    block.margin_right_auto = Some(r_auto);
                    block.margin_left_auto = Some(l_auto);
                }
            }
            "margin-top" => block.margin_top = parse_length(val),
            "margin-right" => {
                if val.eq_ignore_ascii_case("auto") {
                    block.margin_right_auto = Some(true);
                    block.margin_right = Some(CssLength::Px(0.0));
                } else {
                    block.margin_right = parse_length(val);
                }
            }
            "margin-bottom" => block.margin_bottom = parse_length(val),
            "margin-left" => {
                if val.eq_ignore_ascii_case("auto") {
                    block.margin_left_auto = Some(true);
                    block.margin_left = Some(CssLength::Px(0.0));
                } else {
                    block.margin_left = parse_length(val);
                }
            }
            "padding" => {
                if let Some((t, r, b, l, _, _)) = parse_four_sides_margin(val) {
                    block.padding_top = Some(t);
                    block.padding_right = Some(r);
                    block.padding_bottom = Some(b);
                    block.padding_left = Some(l);
                }
            }
            "padding-top" => block.padding_top = parse_length(val),
            "padding-right" => block.padding_right = parse_length(val),
            "padding-bottom" => block.padding_bottom = parse_length(val),
            "padding-left" => block.padding_left = parse_length(val),
            _ => {}
        }
    }

    block
}

fn parse_four_sides_margin(
    val: &str,
) -> Option<(CssLength, CssLength, CssLength, CssLength, bool, bool)> {
    let parts: Vec<(CssLength, bool)> = val
        .split_whitespace()
        .filter_map(|t| {
            if t.eq_ignore_ascii_case("auto") {
                Some((CssLength::Px(0.0), true))
            } else {
                parse_length(t).map(|l| (l, false))
            }
        })
        .collect();
    match parts.as_slice() {
        [(a, a_auto)] => Some((*a, *a, *a, *a, *a_auto, *a_auto)),
        [(v, _), (h, h_auto)] => Some((*v, *h, *v, *h, *h_auto, *h_auto)),
        [(t, _), (h, h_auto), (b, _)] => Some((*t, *h, *b, *h, *h_auto, *h_auto)),
        [(t, _), (r, r_auto), (b, _), (l, l_auto)] => Some((*t, *r, *b, *l, *r_auto, *l_auto)),
        _ => None,
    }
}

fn parse_font_size(val: &str) -> Option<CssLength> {
    match val.to_ascii_lowercase().as_str() {
        "xx-small" => Some(CssLength::Em(0.6)),
        "x-small" => Some(CssLength::Em(0.75)),
        "small" => Some(CssLength::Em(0.875)),
        "medium" => Some(CssLength::Em(1.0)),
        "large" => Some(CssLength::Em(1.2)),
        "x-large" => Some(CssLength::Em(1.5)),
        "xx-large" => Some(CssLength::Em(2.0)),
        "smaller" => Some(CssLength::Em(0.8)),
        "larger" => Some(CssLength::Em(1.2)),
        _ => parse_length(val),
    }
}

fn parse_font_weight(val: &str) -> Option<bool> {
    let lower = val.to_ascii_lowercase();
    match lower.as_str() {
        "bold" | "bolder" => Some(true),
        "normal" | "lighter" => Some(false),
        _ => lower.parse::<u16>().ok().map(|n| n >= 600),
    }
}

fn parse_line_height(val: &str) -> Option<LineHeightSpec> {
    let lower = val.trim().to_ascii_lowercase();
    if lower == "normal" {
        return Some(LineHeightSpec::Multiplier(1.55));
    }
    if let Ok(num) = lower.parse::<f64>() {
        if num > 0.0 {
            return Some(LineHeightSpec::Multiplier(num.clamp(1.0, 3.0)));
        }
    }
    parse_length(&lower).map(LineHeightSpec::Length)
}

pub fn parse_length(val: &str) -> Option<CssLength> {
    let s = val.trim().to_ascii_lowercase();
    if s == "0" {
        return Some(CssLength::Px(0.0));
    }
    if let Some(n) = s.strip_suffix("px") {
        return n.trim().parse::<f64>().ok().map(CssLength::Px);
    }
    if let Some(n) = s.strip_suffix("pt") {
        return n
            .trim()
            .parse::<f64>()
            .ok()
            .map(|pt| CssLength::Px(pt * (96.0 / 72.0)));
    }
    if let Some(n) = s.strip_suffix("rem") {
        return n.trim().parse::<f64>().ok().map(CssLength::Rem);
    }
    if let Some(n) = s.strip_suffix("em") {
        return n.trim().parse::<f64>().ok().map(CssLength::Em);
    }
    if let Some(n) = s.strip_suffix('%') {
        return n.trim().parse::<f64>().ok().map(CssLength::Percent);
    }
    None
}

pub fn parse_color(val: &str) -> Option<RgbaColor> {
    let s = val.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    if let Some(inner) = s.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let nums: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<f64>().ok())
            .map(|v| v.clamp(0.0, 255.0) as u8)
            .collect();
        if nums.len() == 3 {
            return Some(RgbaColor::rgb(nums[0], nums[1], nums[2]));
        }
    }
    if let Some(inner) = s.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4 {
            let r = parts[0].trim().parse::<f64>().ok()?.clamp(0.0, 255.0) as u8;
            let g = parts[1].trim().parse::<f64>().ok()?.clamp(0.0, 255.0) as u8;
            let b = parts[2].trim().parse::<f64>().ok()?.clamp(0.0, 255.0) as u8;
            let a = (parts[3].trim().parse::<f64>().ok()?.clamp(0.0, 1.0) * 255.0) as u8;
            return Some(RgbaColor::rgba(r, g, b, a));
        }
    }
    match s.as_str() {
        "black" => Some(RgbaColor::rgb(0, 0, 0)),
        "white" => Some(RgbaColor::rgb(255, 255, 255)),
        "red" => Some(RgbaColor::rgb(220, 38, 38)),
        "green" => Some(RgbaColor::rgb(22, 163, 74)),
        "blue" => Some(RgbaColor::rgb(37, 99, 235)),
        "navy" => Some(RgbaColor::rgb(30, 58, 138)),
        "gray" | "grey" => Some(RgbaColor::rgb(107, 114, 128)),
        "silver" => Some(RgbaColor::rgb(192, 192, 192)),
        "maroon" => Some(RgbaColor::rgb(128, 0, 0)),
        "purple" => Some(RgbaColor::rgb(128, 0, 128)),
        "teal" => Some(RgbaColor::rgb(13, 148, 136)),
        "orange" => Some(RgbaColor::rgb(234, 88, 12)),
        "brown" => Some(RgbaColor::rgb(146, 64, 14)),
        "transparent" => Some(RgbaColor::rgba(0, 0, 0, 0)),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Option<RgbaColor> {
    let bytes = hex.as_bytes();
    match bytes.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(RgbaColor::rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(RgbaColor::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(RgbaColor::rgba(r, g, b, a))
        }
        _ => None,
    }
}

fn strip_css_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("*/") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

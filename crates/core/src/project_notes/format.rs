//! Textul unei notițe: ce scrie VFM în ea și cum citește înapoi.
//!
//! O notiță de fișier arată așa:
//!
//! ```markdown
//! ---
//! vfm: fisier
//! cale: 'C:\Lucru\Suport.CATPart'
//! marime: 123456
//! trimis: 2026-12-24
//! ---
//!
//! %% vfm:legatura %%
//! [Deschide fișierul](file:///C:/Lucru/Suport.CATPart) · Proiect: [[Proiecte/Proiect 1/Proiect 1|Proiect 1]]
//! %% vfm:sfarsit %%
//!
//! ## Comentarii
//!
//! %% vfm:comentarii %%
//! - Verifică raza la colț
//! %% vfm:sfarsit %%
//!
//! ## Notițe
//! ```
//!
//! Textul dintre `%%` e un comentariu Obsidian: nu se vede în modul de citire. VFM scrie doar în
//! antet (cheile lui) și între marcajele lui; restul notiței e al omului și nu se atinge niciodată.
//! Un comentariu e un rând, ca o schimbare într-o parte să nu le strice pe celelalte.

use std::ops::Range;
use std::path::Path;

/// Începutul blocului cu linkurile, scris de VFM.
const LINK: &str = "%% vfm:legatura %%";
/// Începutul blocului cu comentariile.
const COMMENTS: &str = "%% vfm:comentarii %%";
/// Sfârșitul oricărui bloc.
const END: &str = "%% vfm:sfarsit %%";
/// Titlurile din șablon, care nu se arată în VFM.
const COMMENTS_TITLE: &str = "## Comentarii";
const NOTES_TITLE: &str = "## Notițe";

/// Cheia din antet care spune ce fel de notiță e.
pub const KIND_KEY: &str = "vfm";
/// Calea fișierului.
pub const PATH_KEY: &str = "cale";
/// Mărimea fișierului, în octeți: după ea (și după nume) e căutat dacă linkul se rupe.
pub const SIZE_KEY: &str = "marime";
/// Data la care a fost trimis la proiect.
pub const SENT_KEY: &str = "trimis";
/// `lipsa`: omul a spus că fișierul nu mai există.
pub const STATE_KEY: &str = "stare";
/// La export: calea fișierului dinainte de copiere.
const ORIGIN_KEY: &str = "cale_originala";
/// Valoarea lui [`STATE_KEY`] pentru un fișier marcat ca lipsă.
pub const MISSING: &str = "lipsa";

/// Ce fel de notiță e, după antet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Notița principală a unui proiect.
    Project,
    /// Notița unui fișier trimis la proiect.
    File,
}

/// Rândurile unui text, cu poziția fiecăruia; sfârșitul de rând intră în poziție, nu în text.
fn lines(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        let range = at..at + line.len();
        at = range.end;
        (range, line.trim_end_matches(['\n', '\r']))
    })
}

/// Sfârșitul de rând pe care îl folosește notița, ca VFM să scrie la fel.
fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Unde stau rândurile antetului (fără cele două `---`) și unde începe restul notiței.
fn front(text: &str) -> Option<(Range<usize>, usize)> {
    let mut all = lines(text);
    let (first, line) = all.next()?;
    if line.trim_start_matches('\u{feff}').trim_end() != "---" {
        return None;
    }
    all.find(|(_, line)| matches!(line.trim_end(), "---" | "..."))
        .map(|(last, _)| (first.end..last.start, last.end))
}

/// Rândurile unei chei din antet: poziția (cu rândurile care o continuă) și valoarea, necitită.
fn field_at(text: &str, key: &str) -> Option<(Range<usize>, String)> {
    let (inner, _) = front(text)?;
    let start = inner.start;
    let mut found: Option<(Range<usize>, String)> = None;
    for (range, line) in lines(&text[inner]) {
        let range = start + range.start..start + range.end;
        if let Some((at, value)) = &mut found {
            // Obsidian poate rupe o valoare lungă pe mai multe rânduri, cu spații în față.
            if !line.starts_with([' ', '\t']) {
                break;
            }
            at.end = range.end;
            value.push('\n');
            value.push_str(line.trim());
        } else if let Some(value) = line.strip_prefix(key).and_then(|l| l.strip_prefix(':')) {
            found = Some((range, value.trim().to_owned()));
        }
    }
    found
}

/// Valoarea unei chei din antet.
pub fn field(text: &str, key: &str) -> Option<String> {
    let (_, raw) = field_at(text, key)?;
    let value = scalar(&raw);
    (!value.is_empty()).then_some(value)
}

/// O valoare YAML pe un rând, cum o scriu VFM (cu `'`) sau Obsidian (fără ghilimele sau cu `"`).
fn scalar(raw: &str) -> String {
    let (first, rest) = raw.split_once('\n').unwrap_or((raw, ""));
    if matches!(first, ">" | ">-" | "|" | "|-") {
        // Text rupt pe rânduri: ghilimelele și `#` din el sunt text.
        return rest.replace('\n', " ").trim().to_owned();
    }
    let joined = raw.replace('\n', " ");
    let value = joined.trim();
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return unescape(inner);
    }
    let end = value.find(" #").unwrap_or(value.len());
    value[..end].trim_end().to_owned()
}

/// Secvențele cu `\` dintr-o valoare între ghilimele duble.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let digits = match chars.next() {
            Some('n') => {
                out.push('\n');
                continue;
            }
            Some('t') => {
                out.push('\t');
                continue;
            }
            Some('x') => 2,
            Some('u') => 4,
            Some('U') => 8,
            Some(other) => {
                out.push(other);
                continue;
            }
            None => break,
        };
        let hex: String = chars.by_ref().take(digits).collect();
        if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
            out.push(c);
        }
    }
    out
}

/// Un text ca valoare YAML între `'`, unde `\` nu are înțeles special (deci căile rămân lizibile).
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace(['\n', '\r'], " ").replace('\'', "''"))
}

/// Notița cu cheia `key` pusă la `value` (scrisă gata ca YAML), sau scoasă.
fn with_raw_field(text: &str, key: &str, value: Option<&str>) -> String {
    let eol = eol(text);
    let line = value.map_or_else(String::new, |value| format!("{key}: {value}{eol}"));
    let at = match (field_at(text, key), front(text)) {
        (Some((range, _)), _) => range,
        (None, Some((inner, _))) => inner.end..inner.end,
        (None, None) if value.is_some() => {
            let body = text.trim_start_matches('\u{feff}');
            return format!("---{eol}{line}---{eol}{body}");
        }
        (None, None) => return text.to_owned(),
    };
    splice(text, at, &line)
}

/// `text` cu bucata de la `at` înlocuită.
fn splice(text: &str, at: Range<usize>, with: &str) -> String {
    let mut out = String::with_capacity(text.len() + with.len());
    out.push_str(&text[..at.start]);
    out.push_str(with);
    out.push_str(&text[at.end..]);
    out
}

/// Ce fel de notiță e; `None` pentru o notiță obișnuită, a omului.
pub fn kind(text: &str) -> Option<Kind> {
    match field(text, KIND_KEY)?.as_str() {
        "proiect" => Some(Kind::Project),
        "fisier" | "fișier" => Some(Kind::File),
        _ => None,
    }
}

/// Un bloc al lui VFM: rândurile dintre marcaje și tot blocul, cu marcaje cu tot.
struct Block {
    inner: Range<usize>,
    whole: Range<usize>,
    /// Marcajul de sfârșit există; altfel l-a șters cineva, iar blocul ține cât țin rândurile de
    /// listă de după început.
    closed: bool,
}

/// Găsește blocul care începe cu `marker`.
fn block(text: &str, marker: &str) -> Option<Block> {
    let mut all = lines(text);
    let (start, _) = all.find(|(_, line)| line.trim() == marker)?;
    let mut listed = start.end;
    let mut in_list = true;
    for (range, line) in all {
        let line = line.trim();
        if line == END {
            return Some(Block {
                inner: start.end..range.start,
                whole: start.start..range.end,
                closed: true,
            });
        }
        // Alt bloc începe: al acesta nu mai are sfârșit.
        if line == LINK || line == COMMENTS {
            break;
        }
        in_list &= line.is_empty() || line.starts_with("- ");
        if in_list && !line.is_empty() {
            listed = range.end;
        }
    }
    Some(Block {
        inner: start.end..listed,
        whole: start.start..listed,
        closed: false,
    })
}

/// Un rând din blocul de comentarii: ce e în fața textului (spații și liniuța) și textul.
fn split_bullet(line: &str) -> (&str, &str) {
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    let bullet = ["- ", "* ", "+ "]
        .iter()
        .find(|b| rest.starts_with(**b))
        .map_or(0, |b| b.len());
    line.split_at(indent + bullet)
}

/// Comentariile, cu poziția fiecărui rând în notiță.
fn comment_lines(text: &str) -> Vec<(Range<usize>, &str)> {
    let Some(block) = block(text, COMMENTS) else {
        return Vec::new();
    };
    let start = block.inner.start;
    lines(&text[block.inner])
        .filter(|(_, line)| !split_bullet(line).1.trim().is_empty())
        .map(|(range, line)| (start + range.start..start + range.end, line))
        .collect()
}

/// Comentariile din blocul lui VFM, de sus în jos, fără liniuțe.
pub fn comments(text: &str) -> Vec<String> {
    comment_lines(text)
        .into_iter()
        .map(|(_, line)| split_bullet(line).1.trim().to_owned())
        .collect()
}

/// Un comentariu scris în VFM, bun de pus pe un rând: fără rânduri noi și fără `%%`, care ar
/// strica marcajele.
pub fn clean_comment(comment: &str) -> String {
    let one_line: Vec<&str> = comment.split_whitespace().collect();
    one_line.join(" ").replace("%%", "% %")
}

/// Notița cu încă un comentariu, la sfârșitul blocului. Dacă blocul nu mai e (l-a șters cineva), e
/// făcut la loc la sfârșitul notiței.
pub fn with_comment(text: &str, comment: &str) -> String {
    let comment = clean_comment(comment);
    if comment.is_empty() {
        return text.to_owned();
    }
    let eol = eol(text);
    let Some(block) = block(text, COMMENTS) else {
        let gap = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            eol
        };
        return format!(
            "{text}{gap}{eol}{COMMENTS_TITLE}{eol}{eol}{COMMENTS}{eol}- {comment}{eol}{END}{eol}"
        );
    };
    let gap = if text[..block.inner.end].ends_with('\n') {
        ""
    } else {
        eol
    };
    let end = if block.closed {
        String::new()
    } else {
        format!("{END}{eol}")
    };
    // Rândurile goale de la sfârșitul blocului rămân după comentariul nou.
    let at = comment_lines(text)
        .last()
        .filter(|_| block.closed)
        .map_or(block.inner.end, |(range, _)| range.end);
    splice(text, at..at, &format!("{gap}- {comment}{eol}{end}"))
}

/// Notița în care comentariul `old` a devenit `new`; gol îl șterge. `near` e locul lui în listă:
/// dintre mai multe la fel, se schimbă cel mai apropiat. `None` dacă `old` nu mai e acolo.
pub fn with_edited_comment(text: &str, near: usize, old: &str, new: &str) -> Option<String> {
    let new = clean_comment(new);
    let (_, (range, line)) = comment_lines(text)
        .into_iter()
        .enumerate()
        .filter(|(_, (_, line))| split_bullet(line).1.trim() == old)
        .min_by_key(|(ix, _)| ix.abs_diff(near))?;
    if new.is_empty() {
        return Some(splice(text, range, ""));
    }
    let bullet = split_bullet(line).0;
    let end = &text[range.start + line.len()..range.end];
    Some(splice(text, range, &format!("{bullet}{new}{end}")))
}

/// Ce a mai scris omul în notiță, în afara blocurilor lui VFM: fără antet, fără titlul cu numele
/// fișierului și fără titlurile din șablon.
pub fn more(text: &str, name: &str) -> String {
    let body = front(text).map_or(0, |(_, body)| body);
    let blocks: Vec<Range<usize>> = [LINK, COMMENTS]
        .iter()
        .filter_map(|marker| block(text, marker))
        .map(|b| b.whole)
        .collect();
    let mut out: Vec<&str> = Vec::new();
    for (range, line) in lines(text) {
        let ours = range.start < body
            || blocks.iter().any(|b| b.contains(&range.start))
            || line.strip_prefix("# ").is_some_and(|t| t.trim() == name)
            || matches!(line.trim_end(), COMMENTS_TITLE | NOTES_TITLE);
        // Un singur rând gol la rând.
        if ours || (line.trim().is_empty() && out.last().is_none_or(|l| l.is_empty())) {
            continue;
        }
        out.push(if line.trim().is_empty() { "" } else { line });
    }
    out.join("\n").trim_end().to_owned()
}

/// Unde duce linkul unei notițe.
#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    /// Un fișier din afara vault-ului, cu calea lui întreagă.
    Outside(&'a Path),
    /// Un fișier din vault, cu calea față de rădăcina vault-ului.
    Inside(&'a Path),
}

impl Target<'_> {
    /// Calea, cum e scrisă în antet: întreagă, sau relativă (cu `/`) pentru un fișier din vault.
    fn field(self) -> String {
        match self {
            Self::Outside(path) => path.to_string_lossy().into_owned(),
            Self::Inside(path) => forward(path),
        }
    }

    /// Linkul pe care îl deschide Obsidian.
    fn link(self) -> String {
        match self {
            Self::Outside(path) => file_url(path),
            Self::Inside(path) => escaped(&forward(path)),
        }
    }
}

/// O cale cu `/` în loc de `\`, cum le scrie Obsidian.
pub(super) fn forward(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

/// Semnele care ar strica un link markdown sau o adresă, scrise ca `%XX`. Diacriticele rămân cum
/// sunt: Windows citește altfel octeții scriși așa în adresele `file:`.
fn escaped(text: &str) -> String {
    use std::fmt::Write as _;
    text.chars().fold(String::new(), |mut out, c| {
        if matches!(
            c,
            ' ' | '%'
                | '#'
                | '?'
                | '('
                | ')'
                | '<'
                | '>'
                | '['
                | ']'
                | '|'
                | '"'
                | '\\'
                | '`'
                | '*'
        ) || c.is_ascii_control()
        {
            // Într-un String, scrierea nu poate eșua.
            let _ = write!(out, "%{:02X}", u32::from(c));
        } else {
            out.push(c);
        }
        out
    })
}

/// Adresa `file:` a unui fișier: `file:///C:/…`, sau `file://server/…` pentru unul de pe un server.
pub fn file_url(path: &Path) -> String {
    let path = escaped(&forward(&crate::path::unverbatim(path)));
    path.strip_prefix("//").map_or_else(
        || format!("file:///{}", path.trim_start_matches('/')),
        |server| format!("file://{server}"),
    )
}

/// Un link Obsidian spre o notiță: calea din vault fără `.md` și numele arătat.
fn wiki_link(note: &Path, shown: &str) -> String {
    let path = forward(&note.with_extension(""));
    format!("[[{path}|{}]]", shown.replace(['|', '[', ']'], "-"))
}

/// Rândul cu linkurile, dintre marcajele lui VFM.
fn link_line(target: Target<'_>, missing: bool, project: &Project<'_>) -> String {
    let project = wiki_link(project.note, project.name);
    if missing {
        return format!(
            "Fișierul lipsește (era la `{}`) · Proiect: {project}",
            target.field().replace('`', "'")
        );
    }
    let mut line = format!("[Deschide fișierul]({})", target.link());
    if let Target::Outside(path) = target
        && let Some(folder) = path.parent()
    {
        line = format!("{line} · [Deschide folderul]({})", file_url(folder));
    }
    format!("{line} · Proiect: {project}")
}

/// Proiectul în care stă o notiță: numele și notița lui principală (calea din vault).
#[derive(Clone, Copy, Debug)]
pub struct Project<'a> {
    /// Numele proiectului.
    pub name: &'a str,
    /// Notița principală, față de rădăcina vault-ului.
    pub note: &'a Path,
}

/// Blocul din notița proiectului în locul căruia pluginul Obsidian arată fișierele.
const LIST: &str = "vfm-fisiere";

/// Un fișier din lista scrisă de [`with_list`].
#[derive(Clone, Debug)]
pub struct Listed {
    /// Numele fișierului.
    pub name: String,
    /// Copia lui, față de folderul exportat; `None` dacă nu a ajuns în export.
    pub copy: Option<std::path::PathBuf>,
    /// Comentariile.
    pub comments: Vec<String>,
}

/// Notița proiectului cu lista fișierelor scrisă în text, în locul blocului pe care îl desenează
/// pluginul: un export se citește și unde pluginul nu e. Fără bloc, notița rămâne cum e.
pub fn with_list(text: &str, files: &[Listed]) -> String {
    let mut all = lines(text);
    let start = all.find(|(_, line)| {
        line.trim()
            .strip_prefix("```")
            .is_some_and(|language| language.trim() == LIST)
    });
    let Some((start, _)) = start else {
        return text.to_owned();
    };
    let end = all
        .find(|(_, line)| line.trim() == "```")
        .map_or(start.end, |(range, _)| range.end);
    let eol = eol(text);
    let list: String = files
        .iter()
        .flat_map(|file| {
            let name = file.name.replace(['[', ']'], "-");
            let first = match &file.copy {
                Some(copy) => format!("- [{name}]({}){eol}", Target::Inside(copy).link()),
                None => format!("- {name} (nu e în export){eol}"),
            };
            let comments = file.comments.iter().map(|c| format!("  - {c}{eol}"));
            std::iter::once(first).chain(comments)
        })
        .collect();
    splice(text, start.start..end, &list)
}

/// Notița nouă a unui fișier trimis la proiect. Fără titlu cu numele fișierului: Obsidian arată deja
/// numele notiței deasupra ei.
pub fn file_note(
    target: Target<'_>,
    size: Option<u64>,
    today: &str,
    project: &Project<'_>,
    comment: &str,
) -> String {
    let size = size.map_or_else(String::new, |size| format!("{SIZE_KEY}: {size}\n"));
    let comment = clean_comment(comment);
    let comment = if comment.is_empty() {
        String::new()
    } else {
        format!("- {comment}\n")
    };
    format!(
        "---\n{KIND_KEY}: fisier\n{PATH_KEY}: {}\n{size}{SENT_KEY}: {today}\n---\n\n\
         {LINK}\n{}\n{END}\n\n{COMMENTS_TITLE}\n\n{COMMENTS}\n{comment}{END}\n\n{NOTES_TITLE}\n\n",
        quoted(&target.field()),
        link_line(target, false, project),
    )
}

/// Notița care duce acum spre `target` (fișierul a fost mutat, redenumit sau găsit din nou).
pub fn with_target(
    text: &str,
    target: Target<'_>,
    size: Option<u64>,
    project: &Project<'_>,
) -> String {
    let text = with_raw_field(text, PATH_KEY, Some(&quoted(&target.field())));
    let size = size.map(|s| s.to_string());
    let text = match &size {
        Some(size) => with_raw_field(&text, SIZE_KEY, Some(size)),
        None => text,
    };
    let text = with_raw_field(&text, STATE_KEY, None);
    with_link_line(&text, &link_line(target, false, project))
}

/// Notița dintr-un export, cu locul din care vine fișierul.
pub fn with_origin(text: &str, file: &Path) -> String {
    with_raw_field(text, ORIGIN_KEY, Some(&quoted(&file.to_string_lossy())))
}

/// Notița unui fișier marcat ca lipsă; `remark` (de exemplu „șters intenționat”) ajunge comentariu.
pub fn with_missing(
    text: &str,
    target: Target<'_>,
    remark: &str,
    today: &str,
    project: &Project<'_>,
) -> String {
    let text = with_raw_field(text, STATE_KEY, Some(MISSING));
    let text = with_link_line(&text, &link_line(target, true, project));
    let remark = clean_comment(remark);
    let line = if remark.is_empty() {
        format!("Fișier lipsă din {today}")
    } else {
        format!("Fișier lipsă din {today}: {remark}")
    };
    with_comment(&text, &line)
}

/// Pune rândul cu linkurile în blocul lui; dacă blocul nu mai e, îl face la loc sub antet.
fn with_link_line(text: &str, line: &str) -> String {
    let eol = eol(text);
    let whole = format!("{LINK}{eol}{line}{eol}{END}{eol}");
    if let Some(block) = block(text, LINK) {
        // Fără sfârșit, rândul vechi cu linkurile rămâne în notiță: nu ghicim până unde ține.
        return splice(text, block.whole, &whole);
    }
    let body = front(text).map_or(0, |(_, body)| body);
    splice(text, body..body, &format!("{eol}{whole}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project<'static> {
        Project {
            name: "Proiect 1",
            note: Path::new("Proiecte/Proiect 1/Proiect 1.md"),
        }
    }

    fn note(comment: &str) -> String {
        file_note(
            Target::Outside(Path::new("/lucru/piese mari/Suport.CATPart")),
            Some(1234),
            "2026-12-24",
            &project(),
            comment,
        )
    }

    #[test]
    fn a_new_note_reads_back() {
        let text = note("Verifică raza\nla colț");
        assert_eq!(kind(&text), Some(Kind::File));
        assert_eq!(
            field(&text, PATH_KEY).as_deref(),
            Some("/lucru/piese mari/Suport.CATPart")
        );
        assert_eq!(field(&text, SIZE_KEY).as_deref(), Some("1234"));
        assert_eq!(field(&text, SENT_KEY).as_deref(), Some("2026-12-24"));
        assert_eq!(field(&text, STATE_KEY), None);
        assert_eq!(comments(&text), ["Verifică raza la colț"]);
        assert_eq!(more(&text, "Suport.CATPart"), "");
        assert!(text.contains("(file:///lucru/piese%20mari/Suport.CATPart)"));
        assert!(text.contains("[[Proiecte/Proiect 1/Proiect 1|Proiect 1]]"));
        assert!(comments(&note("")).is_empty());
    }

    /// Același fișier îl citesc și testele pluginului Obsidian, care arată de aici numele, linkul și
    /// comentariile în notița proiectului.
    #[test]
    fn the_obsidian_plugin_knows_this_note() {
        let known = include_str!("../../../../obsidian/test/fisier-trimis.md");
        assert_eq!(note("Verifică raza la colț"), known.replace("\r\n", "\n"));
    }

    #[test]
    fn an_exported_project_note_lists_its_files() {
        let known = include_str!("../../../../obsidian/test/proiect-nou.md").replace("\r\n", "\n");
        let files = [
            Listed {
                name: "Suport [1].step".to_owned(),
                copy: Some("Fisiere/Suport [1].step".into()),
                comments: vec!["unu".to_owned(), "doi".to_owned()],
            },
            Listed {
                name: "dispărut.pdf".to_owned(),
                copy: None,
                comments: Vec::new(),
            },
        ];
        let list = "- [Suport -1-.step](Fisiere/Suport%20%5B1%5D.step)\n  - unu\n  - doi\n\
                    - dispărut.pdf (nu e în export)\n";
        assert_eq!(
            with_list(&known, &files),
            known.replace("```vfm-fisiere\n```\n", list)
        );
        assert_eq!(with_list("fără bloc", &files), "fără bloc");
    }

    #[test]
    fn a_path_reads_back_however_obsidian_rewrote_it() {
        let windows = r"C:\Lucru\Piesă 'nouă' #2.CATPart";
        for written in [
            r"cale: 'C:\Lucru\Piesă ''nouă'' #2.CATPart'",
            r#"cale: "C:\\Lucru\\Piesă 'nouă' #2.CATPart""#,
            r#"cale: "C:\\Lucru\\Pies\u0103 'nouă' #2.CATPart""#,
            "cale: >-\n  C:\\Lucru\\Piesă\n  'nouă' #2.CATPart",
        ] {
            let text = format!("---\nvfm: fisier\n{written}\ntrimis: azi\n---\ntext\n");
            assert_eq!(
                field(&text, PATH_KEY).as_deref(),
                Some(windows),
                "{written}"
            );
            assert_eq!(field(&text, SENT_KEY).as_deref(), Some("azi"));
        }
        let plain = "---\nvfm: fisier\ncale: C:\\Lucru\\a b.pdf # vechi\n---\n";
        assert_eq!(field(plain, PATH_KEY).as_deref(), Some(r"C:\Lucru\a b.pdf"));
    }

    #[test]
    fn ordinary_notes_are_not_ours() {
        assert_eq!(kind("# Titlu\nvfm: fisier\n"), None);
        assert_eq!(kind("---\ntags: [a]\n---\nvfm: fisier\n"), None);
        assert_eq!(kind("---\nvfm: fisier\n"), None, "antet neînchis");
        assert_eq!(kind("---\nvfm: altceva\n---\n"), None);
        assert_eq!(kind("---\nvfm: proiect\n---\n"), Some(Kind::Project));
        assert_eq!(
            kind("\u{feff}---\r\nvfm: proiect\r\n---\r\n"),
            Some(Kind::Project)
        );
        assert_eq!(kind(""), None);
    }

    #[test]
    fn comments_are_added_after_the_others() {
        let text = with_comment(&note("unu"), "doi");
        assert_eq!(comments(&text), ["unu", "doi"]);
        let text = with_comment(&note(""), "singur");
        assert_eq!(comments(&text), ["singur"]);
        assert_eq!(with_comment(&text, "  \n "), text, "gol: nimic de scris");
    }

    #[test]
    fn a_comment_changes_alone() {
        let text = with_comment(&with_comment(&note("unu"), "doi"), "trei");
        let edited = with_edited_comment(&text, 1, "doi", "doi și jumătate").expect("e acolo");
        assert_eq!(comments(&edited), ["unu", "doi și jumătate", "trei"]);
        assert_eq!(edited.replace(" și jumătate", ""), text, "restul e neatins");
        let gone = with_edited_comment(&text, 1, "doi", "").expect("e acolo");
        assert_eq!(comments(&gone), ["unu", "trei"]);
        assert_eq!(with_edited_comment(&text, 1, "altul", "x"), None);
    }

    #[test]
    fn of_two_equal_comments_the_nearest_changes() {
        let text = with_comment(&with_comment(&note("la fel"), "mijloc"), "la fel");
        let edited = with_edited_comment(&text, 2, "la fel", "nou").expect("e acolo");
        assert_eq!(comments(&edited), ["la fel", "mijloc", "nou"]);
    }

    #[test]
    fn what_is_written_in_obsidian_stays_and_is_shown() {
        let text = note("al meu") + "Din proiectul 1:\n\n\n- masa 120 g\n";
        assert_eq!(
            more(&text, "Suport.CATPart"),
            "Din proiectul 1:\n\n- masa 120 g"
        );
        let edited = with_comment(&text, "încă unul");
        assert!(edited.ends_with("Din proiectul 1:\n\n\n- masa 120 g\n"));
        assert_eq!(
            more(&edited, "Suport.CATPart"),
            more(&text, "Suport.CATPart")
        );
    }

    #[test]
    fn comments_written_in_obsidian_inside_the_block_are_read_too() {
        let text = note("unu").replace("- unu\n", "- unu\n  - sub unu\nfără liniuță\n\n");
        assert_eq!(comments(&text), ["unu", "sub unu", "fără liniuță"]);
        let edited = with_edited_comment(&text, 1, "sub unu", "alt text").expect("e acolo");
        assert!(
            edited.contains("\n  - alt text\n"),
            "liniuța și spațiile rămân"
        );
        let added = with_comment(&text, "ultimul");
        assert_eq!(comments(&added).last().map(String::as_str), Some("ultimul"));
    }

    #[test]
    fn a_deleted_block_or_marker_loses_nothing() {
        let whole = note("unu") + "notița mea\n";
        // Marcajul de sfârșit al comentariilor șters: ce e după listă rămâne al omului.
        let last = whole.rfind(END).expect("are sfârșit");
        let open = format!("{}{}", &whole[..last], &whole[last + END.len() + 1..]);
        assert_eq!(comments(&open), ["unu"]);
        assert_eq!(more(&open, "Suport.CATPart"), "notița mea");
        let fixed = with_comment(&open, "doi");
        assert_eq!(comments(&fixed), ["unu", "doi"]);
        assert_eq!(more(&fixed, "Suport.CATPart"), "notița mea");
        // Fără bloc deloc: e făcut la loc, la sfârșit.
        let bare = "---\nvfm: fisier\ncale: 'x'\n---\ntext";
        let fixed = with_comment(bare, "nou");
        assert!(fixed.starts_with(bare));
        assert_eq!(comments(&fixed), ["nou"]);
        assert_eq!(more(&fixed, "x"), "text");
    }

    #[test]
    fn a_comment_cant_break_the_markers() {
        let text = with_comment(&note(""), "%% vfm:sfarsit %% gata");
        assert_eq!(comments(&text), ["% % vfm:sfarsit % % gata"]);
        assert_eq!(comments(&with_comment(&text, "după")).len(), 2);
    }

    #[test]
    fn windows_line_endings_stay() {
        let text = note("unu").replace('\n', "\r\n");
        let edited = with_comment(&text, "doi");
        assert_eq!(comments(&edited), ["unu", "doi"]);
        let edited = with_edited_comment(&edited, 0, "unu", "1").expect("e acolo");
        let edited = with_target(
            &edited,
            Target::Outside(Path::new("/nou/S.CATPart")),
            Some(9),
            &project(),
        );
        assert_eq!(edited.matches('\n').count(), edited.matches("\r\n").count());
        assert_eq!(comments(&edited), ["1", "doi"]);
    }

    #[test]
    fn a_moved_file_changes_only_the_link() {
        let text = note("unu") + "al omului\n";
        let moved = with_target(
            &text,
            Target::Inside(Path::new("Proiecte/Proiect 1/Fisiere/Suport (2).pdf")),
            Some(77),
            &project(),
        );
        assert_eq!(
            field(&moved, PATH_KEY).as_deref(),
            Some("Proiecte/Proiect 1/Fisiere/Suport (2).pdf")
        );
        assert_eq!(field(&moved, SIZE_KEY).as_deref(), Some("77"));
        assert!(moved.contains("(Proiecte/Proiect%201/Fisiere/Suport%20%282%29.pdf)"));
        assert!(!moved.contains("file://"));
        assert_eq!(comments(&moved), ["unu"]);
        assert_eq!(more(&moved, "Suport.CATPart"), "al omului");
    }

    #[test]
    fn a_missing_file_says_so_until_it_is_linked_again() {
        let old = Target::Outside(Path::new("/lucru/Suport.CATPart"));
        let text = with_missing(
            &note("unu"),
            old,
            "șters intenționat",
            "2026-12-25",
            &project(),
        );
        assert_eq!(field(&text, STATE_KEY).as_deref(), Some(MISSING));
        assert_eq!(
            comments(&text),
            ["unu", "Fișier lipsă din 2026-12-25: șters intenționat"]
        );
        assert!(!text.contains("[Deschide fișierul]"));
        let back = with_target(&text, old, Some(1), &project());
        assert_eq!(field(&back, STATE_KEY), None);
        assert!(back.contains("[Deschide fișierul]"));
        assert_eq!(comments(&back).len(), 2, "urma rămâne");
    }

    #[test]
    fn addresses_of_files() {
        assert_eq!(
            file_url(Path::new("/a b/ș#1.pdf")),
            "file:///a%20b/ș%231.pdf"
        );
        assert_eq!(
            file_url(Path::new("//server/x/y.pdf")),
            "file://server/x/y.pdf"
        );
        if cfg!(windows) {
            assert_eq!(
                file_url(Path::new(r"C:\a b\x.pdf")),
                "file:///C:/a%20b/x.pdf"
            );
            assert_eq!(
                file_url(Path::new(r"\\server\x\y.pdf")),
                "file://server/x/y.pdf"
            );
        }
    }
}

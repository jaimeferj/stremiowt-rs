//! Checks the decision records in `docs/adr`: each page says its status and who decided, and the
//! index says the same as the pages. It is in this crate because it is the quickest one to build.

use std::collections::BTreeMap;
use std::path::Path;

const INDEX: &str = "README.md";
const TEMPLATE: &str = "template.md";
const OPEN: &str = "Open for the user";

/// Text of each page by file name, the index and the template included.
type Pages = BTreeMap<String, String>;

fn field<'a>(page: &'a str, name: &str) -> &'a str {
    let start = format!("- **{name}:** ");
    let mut header = page.lines().take_while(|line| !line.starts_with("## "));
    header
        .find_map(|line| line.strip_prefix(&start))
        .unwrap_or("")
        .trim()
}

/// Lines of a `##` section that start with `start`.
fn lines<'a>(page: &'a str, section: &str, start: &str) -> Vec<&'a str> {
    page.lines()
        .skip_while(|line| line.strip_prefix("## ") != Some(section))
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with(start))
        .collect()
}

/// Where the links go, without `#section`. Links to the web and inside the page are left out.
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("](")
        .skip(1)
        .filter_map(|rest| rest.split([')', '#']).next())
        .filter(|link| !link.is_empty() && !link.contains("://"))
}

fn problems(pages: &Pages, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    // What the index must say: section, line.
    let mut expected = Vec::new();

    for (file, page) in pages {
        for link in links(page).filter(|link| !exists(link)) {
            found.push(format!("{file}: links to {link}, which does not exist"));
        }
        if file == INDEX || file == TEMPLATE {
            continue;
        }

        let title = page.lines().next().and_then(|line| line.strip_prefix("# "));
        let title = title.unwrap_or_else(|| {
            found.push(format!("{file}: the first line is not a \"# \" title"));
            ""
        });
        let [status, date, by, built] =
            ["Status", "Date", "Decided by", "Built"].map(|name| field(page, name));

        if date.is_empty() {
            found.push(format!("{file}: no \"Date\""));
        }
        if !["user", "agent", "user and agent"].contains(&by) {
            found.push(format!(
                "{file}: \"Decided by\" must be user, agent, or user and agent"
            ));
        }
        if by.contains("user") && !page.lines().any(|line| line.starts_with("> ")) {
            found.push(format!(
                "{file}: says that the user decided, but does not quote the user"
            ));
        }
        if !["no", "partly", "yes"].contains(&built.split([',', ':', ' ']).next().unwrap_or("")) {
            found.push(format!(
                "{file}: \"Built\" must start with no, partly or yes"
            ));
        }

        let row = format!("| [{title}]({file}) | {by} | {built} |");
        match status {
            "accepted" => expected.push(("What holds today", row)),
            "proposed" => expected.push(("Proposed", row)),
            _ => match status.strip_prefix("replaced by ") {
                Some(new) if links(new).any(|link| link != file && pages.contains_key(link)) => {
                    expected.push(("Replaced", format!("| [{title}]({file}) | {new} |")));
                }
                _ => found.push(format!(
                    "{file}: \"Status\" must be accepted, proposed, or replaced by [title](page.md)"
                )),
            },
        }
        for question in lines(page, OPEN, "- ") {
            expected.push((OPEN, format!("{question} ([page]({file}))")));
        }
    }

    let index = pages.get(INDEX).map_or("", String::as_str);
    for (section, start) in [
        (OPEN, "- "),
        ("What holds today", "| ["),
        ("Proposed", "| ["),
        ("Replaced", "| ["),
    ] {
        let mut written = lines(index, section, start);
        for (_, line) in expected.iter().filter(|(place, _)| *place == section) {
            match written.iter().position(|have| have == line) {
                Some(at) => drop(written.remove(at)),
                None => found.push(format!("{INDEX}: add to \"{section}\":\n    {line}")),
            }
        }
        for line in written {
            found.push(format!(
                "{INDEX}: remove from \"{section}\", it is repeated or out of date:\n    {line}"
            ));
        }
    }
    found
}

#[test]
fn the_index_says_the_same_as_the_pages() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/adr");
    let mut pages = Pages::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        pages.insert(name, std::fs::read_to_string(&path).unwrap());
    }
    let found = problems(&pages, |link| folder.join(link).exists());
    assert!(found.is_empty(), "docs/adr:\n  {}\n", found.join("\n  "));
}

const GOOD: [(&str, &str); 3] = [
    (
        INDEX,
        "# Decisions
## Open for the user
- Blue or green? ([page](new.md))
## What holds today
| [New way](new.md) | user | partly: not tested |
## Proposed
## Replaced
| [Old way](old.md) | [New way](new.md) |
",
    ),
    (
        "new.md",
        "# New way
- **Status:** accepted
- **Date:** 2026-12-28
- **Decided by:** user
- **Built:** partly: not tested

> do it the new way

## Open for the user
- Blue or green?
",
    ),
    (
        "old.md",
        "# Old way
- **Status:** replaced by [New way](new.md)
- **Date:** 2026-12-27
- **Decided by:** agent
- **Built:** yes
",
    ),
];

/// The good pages, after changing one text in one of them.
fn found_after(file: &str, from: &str, to: &str) -> String {
    let mut pages: Pages = GOOD.map(|(k, v)| (k.into(), v.into())).into();
    let page = pages.get_mut(file).unwrap();
    assert!(page.contains(from), "{from:?} is not in {file}");
    *page = page.replace(from, to);
    problems(&pages, |link| GOOD.iter().any(|(name, _)| *name == link)).join("\n")
}

#[test]
fn good_pages_pass() {
    assert_eq!(found_after("new.md", "", ""), "");
}

#[test]
fn each_mistake_is_found() {
    for (file, from, to, message) in [
        ("new.md", "accepted", "done", "\"Status\" must be"),
        (
            "new.md",
            "- **Status:** accepted\n",
            "",
            "\"Status\" must be",
        ),
        ("new.md", "- **Date:** 2026-12-28\n", "", "no \"Date\""),
        (
            "new.md",
            "by:** user",
            "by:** lead",
            "\"Decided by\" must be",
        ),
        ("new.md", "> do it", "do it", "does not quote the user"),
        ("new.md", "partly:", "almost:", "\"Built\" must start"),
        ("new.md", "# New way\n", "", "not a \"# \" title"),
        ("new.md", "accepted", "proposed", "add to \"Proposed\""),
        ("new.md", "accepted", "proposed", "remove from \"What holds"),
        ("new.md", "green?", "red?", "add to \"Open for the user\""),
        ("new.md", "do it", "[do](gone.md) it", "links to gone.md"),
        ("old.md", "(new.md)", "(gone.md)", "\"Status\" must be"),
        ("old.md", "(new.md)", "(old.md)", "\"Status\" must be"),
        (
            INDEX,
            "| [New way](new.md) | user",
            "| x",
            "add to \"What holds",
        ),
        (INDEX, "| user |", "| agent |", "remove from \"What holds"),
        (
            INDEX,
            "## Proposed",
            "| [Gone](gone.md) |",
            "links to gone.md",
        ),
    ] {
        let found = found_after(file, from, to);
        assert!(found.contains(message), "{from:?} -> {to:?}: {found:?}");
    }
}

use super::*;
pub(super) fn inspect(i: &Input, out: &mut Findings, _: &Toggle) -> Result<()> {
    if !i.changed {
        return Ok(());
    }
    let tests = pattern!(
        r#"(?m)^\s*(?:#\[(?:\w+::)?test\]|@Test\b|(?:async )?def test_|(?:public |private )?func [Tt]est|fn test_|(?:it|test|describe)\s*\()"#
    );
    if !paths::test(i.path()) && !tests.is_match(i.old) && !tests.is_match(i.source) {
        return Ok(());
    }
    let assertions = pattern!(
        r"\b(?:XCTAssert\w*|XCTFail|assert\w*|expect|require|Assert\.\w+|self\.assert\w*)!?\s*\(|\bassert\s+"
    );
    let named = pattern!(
        r#"(?m)^[ \t]*(?:(?:it|test|describe)\s*\(\s*["']([^"']+)|(?:func|fn|def)\s+((?:[Tt]est)\w+))"#
    );
    let names = |source: &str| {
        named
            .captures_iter(source)
            .filter_map(|m| {
                m.get(1)
                    .or_else(|| m.get(2))
                    .map(|s| s.as_str().to_string())
            })
            .collect::<BTreeSet<_>>()
    };
    if !names(i.old).is_subset(&names(i.source))
        && tests.find_iter(i.old).count() <= tests.find_iter(i.source).count()
    {
        out.line(1, "A named test was removed or renamed.");
    }
    let clean = |source: &str| -> Result<String> {
        let mut bytes = source.as_bytes().to_vec();
        for tree in syntax::trees(i.path(), source)? {
            let mut nodes = vec![];
            syntax::collect(tree.root_node(), &mut nodes);
            for n in nodes.into_iter().filter(|n| n.kind().ends_with("comment")) {
                for c in &mut bytes[n.byte_range()] {
                    if *c != b'\n' {
                        *c = b' '
                    }
                }
            }
        }
        Ok(String::from_utf8(bytes)?)
    };
    let previous = clean(i.old)?;
    let current = clean(i.source)?;
    for (re, msg) in [
        (tests, "A test was removed."),
        (assertions, "A test assertion was removed."),
    ] {
        let before: Vec<_> = re.find_iter(&previous).collect();
        if before.len() > re.find_iter(&current).count() {
            let removed = added(i.source, i.old);
            let line = before
                .iter()
                .map(|m| i.old[..m.start()].matches('\n').count() + 1)
                .find(|l| removed.contains(l))
                .unwrap_or(1);
            out.line(line, msg);
        }
    }
    if i.source.is_empty() && !i.old.is_empty() && !tests.is_match(i.old) {
        out.line(1, "A test file was removed or emptied.");
    }
    // Ignore markers embedded in quoted examples, including test fixtures.
    let strings = pattern!(r#"(?s)""".*?"""|'''.*?'''|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'"#);
    let code = strings.replace_all(&current, |m: &regex::Captures| {
        "\n".repeat(m[0].matches('\n').count())
    });
    for (pos, s) in code.lines().enumerate() {
        let line = pos + 1;
        let skip = pattern!(
            r"\bXCTSkip\w*\b|\.skip\b|\bt\.Skip\w*\(|#\[ignore\b|@(?:pytest\.mark\.)?skip\b|\b(?:xit|xtest|xdescribe)\("
        );
        if i.added.contains(&line) && !s.trim_start().starts_with("//") && skip.is_match(s) {
            out.line(line, "A new skip marker can prevent a test from running.");
        }
    }
    Ok(())
}

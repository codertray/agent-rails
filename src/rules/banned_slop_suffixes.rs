use super::*;
pub(super) struct Check;
impl Rule for Check {
    fn run(&self, f: &File, p: &Params, out: &mut Vec<Value>) -> Result<()> {
        for s in f.symbols.iter().filter(|s| s.definition) {
            if p.suffixes.iter().any(|x| s.name.ends_with(x)) {
                out.push(warn(
                    f,
                    "banned_slop_suffixes",
                    s.line,
                    s.column,
                    s.name.len(),
                    "Replace stacked generic suffixes with a specific name.",
                ))
            }
        }
        Ok(())
    }
}

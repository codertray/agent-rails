use super::*;
pub(super) struct Check;
impl Rule for Check {
    fn run(&self, f: &File, p: &Params, out: &mut Vec<Value>) -> Result<()> {
        for s in f
            .symbols
            .iter()
            .filter(|s| s.definition && !s.test_function && !s.framework_method)
        {
            if let Some(limit) = p.length.filter(|n| s.name.chars().count() > *n) {
                out.push(warn(
                    f,
                    "max_identifier_length",
                    s.line,
                    s.column,
                    s.name.len(),
                    &format!("Declared name exceeds {limit} characters."),
                ))
            }
        }
        Ok(())
    }
}

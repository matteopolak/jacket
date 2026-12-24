//! The recipes a library is built with, `[dependencies]`: their order, and one version of each.
use super::Recipe;

/// A library to build, at the version that was chosen for it.
#[derive(Debug)]
pub struct Chosen {
    pub recipe: Recipe,
    pub version: String,
    /// The places in the order of the libraries it needs and of theirs, in order.
    pub needs: Vec<usize>,
}

/// The libraries `wanted` and the ones they need, each after what it needs itself. `choose` gives
/// the recipe and the version of a name. A library that needs itself in a circle is an error, and
/// so is a version that a recipe does not take.
pub fn order<'a>(
    wanted: impl IntoIterator<Item = &'a str>,
    mut choose: impl FnMut(&str) -> Result<(Recipe, String), String>,
) -> Result<Vec<Chosen>, String> {
    let mut found = Vec::new();

    for name in wanted {
        visit(name, &mut choose, &mut Vec::new(), &mut found)?;
    }

    Ok(found)
}

/// Adds the library `name` after what it needs; its place in the order. `path` holds the names
/// that led to it.
fn visit(
    name: &str,
    choose: &mut impl FnMut(&str) -> Result<(Recipe, String), String>,
    path: &mut Vec<String>,
    found: &mut Vec<Chosen>,
) -> Result<usize, String> {
    if let Some(place) = found.iter().position(|f| f.recipe.name() == name) {
        return Ok(place);
    }

    let circle = path.iter().any(|earlier| earlier == name);

    path.push(name.to_string());

    if circle {
        return Err(format!(
            "these recipes need each other: {}",
            path.join(" needs ")
        ));
    }

    let (recipe, version) = choose(name)?;
    let mut needs: Vec<usize> = Vec::new();

    for (other, range) in recipe.dependencies(&version)? {
        let place = visit(&other, choose, path, found)?;
        let theirs = &found[place];

        let taken = theirs
            .recipe
            .range(&range)
            .and_then(|range| theirs.recipe.takes(&theirs.version, &range))
            .map_err(|e| format!("the {name} recipe needs {other}: {e}"))?;

        if !taken {
            return Err(format!(
                "the {name} recipe needs {other} {range}, and the version here is {}",
                theirs.version
            ));
        }

        needs.extend(theirs.needs.iter().copied().chain([place]));
    }

    needs.sort_unstable();
    needs.dedup();
    path.pop();
    found.push(Chosen {
        recipe,
        version,
        needs,
    });

    Ok(found.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recipe whose `[dependencies]` are `needs`, at version 1.2.
    fn choose(all: &[(&str, &str)], name: &str) -> Result<(Recipe, String), String> {
        let (_, needs) = all
            .iter()
            .find(|(known, _)| *known == name)
            .ok_or_else(|| format!("no recipe `{name}`"))?;
        let text = format!(
            "module = \"M\"\n[source]\ntag = \"v{{version}}\"\n[bindings]\nlibrary = \"libm\"\n[build]\nunits = [\"a.c\"]\n[dependencies]\n{needs}"
        );

        Ok((Recipe::parse(name, &text, &[])?, "1.2".into()))
    }

    fn ordered(all: &[(&str, &str)], wanted: &str) -> Result<Vec<String>, String> {
        let found = order([wanted], |name| choose(all, name))?;

        Ok(found
            .iter()
            .map(|f| {
                let needs: Vec<&str> = f.needs.iter().map(|n| found[*n].recipe.name()).collect();

                format!("{}:{}", f.recipe.name(), needs.join(","))
            })
            .collect())
    }

    #[test]
    fn a_library_comes_after_all_it_needs() {
        let all = [
            ("image", "zip = \">=1\"\nbase = \">=1\""),
            ("zip", "base = \"^1.1\""),
            ("base", ""),
        ];

        assert_eq!(
            ordered(&all, "image").unwrap(),
            ["base:", "zip:base", "image:base,zip"]
        );
    }

    #[test]
    fn a_circle_an_unknown_recipe_and_a_version_out_of_range_are_errors() {
        let circle = [("a", "b = \">=1\""), ("b", "a = \">=1\"")];

        assert_eq!(
            ordered(&circle, "a").unwrap_err(),
            "these recipes need each other: a needs b needs a"
        );
        assert_eq!(
            ordered(&[("a", "gone = \">=1\"")], "a").unwrap_err(),
            "no recipe `gone`"
        );
        assert_eq!(
            ordered(&[("a", "b = \">=2\""), ("b", "")], "a").unwrap_err(),
            "the a recipe needs b >=2, and the version here is 1.2"
        );
    }
}

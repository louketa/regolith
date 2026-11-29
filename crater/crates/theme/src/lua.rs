//! Lua table serializer matching the Python engine's `lua()` byte for byte.

use toml::Value;

#[derive(Clone, Debug)]
pub enum Lua {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<Lua>),
    /// Insertion-ordered, like a Python dict.
    Dict(Vec<(String, Lua)>),
}

impl Lua {
    pub fn str(s: impl Into<String>) -> Lua {
        Lua::Str(s.into())
    }

    pub fn dict<const N: usize>(items: [(&str, Lua); N]) -> Lua {
        Lua::Dict(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn from_toml(v: &Value) -> Lua {
        match v {
            Value::Boolean(b) => Lua::Bool(*b),
            Value::Integer(i) => Lua::Int(*i),
            Value::Float(f) => Lua::Float(*f),
            Value::String(s) => Lua::Str(s.clone()),
            Value::Array(a) => Lua::List(a.iter().map(Lua::from_toml).collect()),
            Value::Table(t) => Lua::Dict(
                t.iter()
                    .map(|(k, v)| (k.clone(), Lua::from_toml(v)))
                    .collect(),
            ),
            Value::Datetime(d) => Lua::Str(d.to_string()),
        }
    }

    /// Mutable access to a dict entry (panics on a non-dict: only used on values built here).
    pub fn entry(&mut self, key: &str) -> &mut Lua {
        match self {
            Lua::Dict(items) => &mut items.iter_mut().find(|(k, _)| k == key).expect("lua key").1,
            _ => panic!("not a dict"),
        }
    }

    pub fn insert(&mut self, key: &str, value: Lua) {
        if let Lua::Dict(items) = self {
            match items.iter_mut().find(|(k, _)| k == key) {
                Some(slot) => slot.1 = value,
                None => items.push((key.to_string(), value)),
            }
        }
    }

    pub fn render(&self) -> String {
        self.render_at(0)
    }

    fn render_at(&self, indent: usize) -> String {
        let pad = "  ".repeat(indent);
        match self {
            Lua::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Lua::Int(i) => i.to_string(),
            Lua::Float(f) => format!("{f:?}"),
            Lua::Str(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
            Lua::List(items) => format!(
                "{{ {} }}",
                items
                    .iter()
                    .map(|x| x.render_at(indent))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Lua::Dict(items) => {
                let inner: String = items
                    .iter()
                    .map(|(k, v)| format!("{pad}  {k} = {},\n", v.render_at(indent + 1)))
                    .collect();
                format!("{{\n{inner}{pad}}}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_follow_python_repr() {
        assert_eq!(Lua::Float(0.8).render(), "0.8");
        assert_eq!(Lua::Float(1.0).render(), "1.0");
        assert_eq!(Lua::Int(0).render(), "0");
        assert_eq!(Lua::Bool(true).render(), "true");
        assert_eq!(Lua::str("it's a \\").render(), "'it\\'s a \\\\'");
    }

    #[test]
    fn lists_and_dicts_have_the_original_spacing() {
        assert_eq!(Lua::List(vec![]).render(), "{  }");
        assert_eq!(
            Lua::List(vec![Lua::Int(1), Lua::str("a")]).render(),
            "{ 1, 'a' }"
        );
        let d = Lua::dict([
            ("a", Lua::Int(1)),
            ("b", Lua::dict([("c", Lua::Bool(false))])),
        ]);
        assert_eq!(d.render(), "{\n  a = 1,\n  b = {\n    c = false,\n  },\n}");
        assert_eq!(Lua::Dict(vec![]).render(), "{\n}");
    }
}

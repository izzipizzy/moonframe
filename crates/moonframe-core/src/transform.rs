//! Run a data connector in a fresh, metered Luau VM. No app or provider handles.

use crate::{Data, Error, component::Library, vm};

/// The chunk receives its input as `...` and returns a data value. The host
/// chooses and validates the input, output schema and permitted acquisition.
pub fn run(source: &str, input: &Data) -> Result<Data, Error> {
    if source.len() > 16 * 1024 {
        return Err(Error::new("Connector source exceeds 16 KiB"));
    }
    let meter = vm::Meter::default();
    let lua = vm::open("connector", &meter, &Library::default(), vm::SMALL_MEMORY)?;
    let result = vm::text(&lua, source, "connector").call(input.to_lua(&lua)?)?;
    Data::read(&result)
}

#[cfg(test)]
mod tests {
    use crate::{Data, transform};

    #[test]
    fn connector_accepts_only_data_and_isolated_luau() -> Result<(), crate::Error> {
        let input = Data::map([("amount", Data::Integer(8))]);
        let result = transform::run(
            "assert(not io and not os and not require and not loadstring and not debug)
             local r = ... return { total = r.amount * 2 }",
            &input,
        )?;
        assert_eq!(result.get("total").and_then(Data::as_f64), Some(16.0));
        for bad in [
            "return function() end",
            "while true do end",
            "return string.rep('a', 30000000)",
        ] {
            assert!(transform::run(bad, &input).is_err());
        }
        Ok(())
    }
}

#[test]
fn both_scans_match_for_raw_values_and_diagnostics() -> Result<(), Error> {
    let lua = Lua::new();
    let cx = Cx::root(&NO_NAMES)
        .element("column")
        .index(2)
        .element("text");
    let names: &[&[&str]] = &[&["type"], &["gap", "width", "label", "x", ""]];
    let build = lua
        .load(
            r#"
        return function(mask)
            local function trap() error("called a metamethod") end
            local t = setmetatable({ type="text", __line=24, gap=0, x=false }, {
                __index=trap, __iter=trap, __len=trap, __pairs=trap
            })
            if bit32.btest(mask, 1) then t[3]=42 t[2]=false t[1]=function() end end
            if bit32.btest(mask, 2) then t[33]=t t[0]=0 t[-1]=t end
            if bit32.btest(mask, 4) then t.label=t t.width=3 t[""]="empty" end
            if bit32.btest(mask, 8) then t[100001]=false end
            if bit32.btest(mask, 16) then t[true]=true end
            if bit32.btest(mask, 32) then t[t]=t end
            if bit32.btest(mask, 64) then t[1.25]=1 end
            if bit32.btest(mask, 128) then t[string.char(255)]=42 end
            if bit32.btest(mask, 256) then t.wdith="bad" end
            if bit32.btest(mask, 512) then t.__line=-1 t.gap=nil end
            return t
        end
    "#,
        )
        .eval::<mlua::Function>()?;
    for mask in 0..1024 {
        let table = build.call::<mlua::Table>(mask)?;
        for pass in 0..2 {
            if pass == 1 {
                table.raw_set(2, 7)?;
                table.raw_set("gap", 1)?;
                table.set_readonly(true);
            }
            let a = Fields::reference(&table, &cx, names);
            let b = Fields::table(&table, &cx, names);
            match (a, b) {
                (Ok(x), Ok(y)) => {
                    assert_eq!(x.items, y.items);
                    assert_eq!(x.slots, y.slots);
                    assert_eq!(x.named, y.named);
                    assert_eq!(x.initials, y.initials);
                    assert_eq!(x.line, y.line);
                },
                (Err(x), Err(y)) => {
                    assert_eq!(x.to_string(), y.to_string());
                    assert_eq!(x.detail(), y.detail());
                },
                _ => panic!("acceptance changed for {mask} pass {pass}"),
            }
        }
    }
    Ok(())
}

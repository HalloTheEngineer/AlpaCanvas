//! `alpa style`: check or print the design-token CSS.

use alpa_client::Error;

pub fn check_style(check: bool) -> Result<(), Error> {
    // Rendering both stylesheets is the validation: an unknown placeholder
    // fails here before it can reach GTK.
    let rendered = crate::style::css(true).map_err(Error::Config)?;
    if !check {
        println!("{rendered}");
        return Ok(());
    }
    let table = crate::style::Style::parse(crate::style::DESIGN_TOML).map_err(Error::Config)?;
    let mut references = Vec::new();
    for css in [crate::style::THEME_CSS, crate::style::LOOK_TRADINGVIEW_CSS] {
        references.extend(crate::style::referenced(css).map_err(Error::Config)?);
    }
    let names = table.names();
    let unused = names
        .iter()
        .filter(|name| !references.contains(name))
        .collect::<Vec<_>>();
    println!(
        "style ok: {} tokens, {} references",
        names.len(),
        references.len()
    );
    if !unused.is_empty() {
        let list = unused
            .iter()
            .map(|name| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        println!("unused tokens: {list}");
    }
    Ok(())
}

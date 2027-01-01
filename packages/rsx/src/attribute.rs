//! Parser for the attribute shared both by elements and components
//!
//! ```rust, ignore
//! rsx! {
//!     div {
//!         class: "my-class",
//!         onclick: move |_| println!("clicked")
//!     }
//!
//!     Component {
//!         class: "my-class",
//!         onclick: move |_| println!("clicked")
//!     }
//! }
//! ```

use super::literal::HotLiteral;
use crate::{innerlude::*, partial_closure::PartialClosure};

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{ToTokens, TokenStreamExt, format_ident, quote, quote_spanned};
use std::fmt::Display;
use syn::{
    Block, Expr, ExprBlock, ExprClosure, ExprIf, Ident, Lit, LitBool, LitFloat, LitInt, LitStr,
    Stmt, Token,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    parse_quote,
    spanned::Spanned,
};

/// A property value in the from of a `name: value` pair with an optional comma.
/// Note that the colon and value are optional in the case of shorthand attributes. We keep them around
/// to support "lossless" parsing in case that ever might be useful.
#[derive(PartialEq, Eq, Clone, Debug, Hash)]
pub struct Attribute {
    /// The name of the attribute (ident or custom)
    ///
    /// IE `class` or `onclick`
    pub name: AttributeName,

    /// The colon that separates the name and value - keep this for lossless parsing
    pub(crate) colon: Option<Token![:]>,

    /// The value of the attribute
    ///
    /// IE `class="my-class"` or `onclick: move |_| println!("clicked")`
    pub value: AttributeValue,

    /// Listener modifiers before the handler expression.
    pub modifiers: EventModifiers,

    /// The comma that separates this attribute from the next one
    /// Used for more accurate completions
    pub comma: Option<Token![,]>,

    /// The element name of this attribute if it is bound to an element.
    /// When parsed for components or freestanding, this will be None
    pub el_name: Option<ElementName>,
}

#[derive(PartialEq, Eq, Clone, Debug, Default, Hash)]
pub struct EventModifiers {
    pub passive: Option<Ident>,
    pub capture: Option<Ident>,
}

impl EventModifiers {
    pub fn is_empty(&self) -> bool {
        self.passive.is_none() && self.capture.is_none()
    }

    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut modifiers = Self::default();
        while input.peek(Ident) {
            let next = input.fork();
            let ident: Ident = next.parse()?;
            let slot = if ident == "passive" {
                &mut modifiers.passive
            } else if ident == "capture" {
                &mut modifiers.capture
            } else {
                break;
            };

            if slot.is_some() {
                return Err(syn::Error::new(
                    ident.span(),
                    format!("duplicate listener modifier `{ident}`"),
                ));
            }

            if !((next.peek(Token![|]) && next.fork().parse::<PartialClosure>().is_ok())
                || next.peek(Token![move])
                || next.peek(Token![async])
                || next.peek(syn::token::Brace)
                || next.peek(Ident))
            {
                break;
            }

            *slot = Some(input.parse()?);
        }
        Ok(modifiers)
    }
}

impl Parse for Attribute {
    fn parse(content: ParseStream) -> syn::Result<Self> {
        // if there's an ident not followed by a colon, it's a shorthand attribute
        if content.peek(Ident::peek_any) && !content.peek2(Token![:]) {
            let ident = parse_raw_ident(content)?;
            let comma = content.parse().ok();

            return Ok(Attribute {
                name: AttributeName::BuiltIn(ident.clone()),
                colon: None,
                value: AttributeValue::Shorthand(ident),
                modifiers: EventModifiers::default(),
                comma,
                el_name: None,
            });
        }

        // Parse the name as either a known or custom attribute
        let name = match content.peek(LitStr) {
            true => AttributeName::Custom(content.parse::<LitStr>()?),
            false => AttributeName::BuiltIn(parse_raw_ident(content)?),
        };

        // Ensure there's a colon
        let colon = Some(content.parse::<Token![:]>()?);
        let modifiers = if name.is_likely_event() {
            EventModifiers::parse(content)?
        } else {
            EventModifiers::default()
        };

        // todo: make this cleaner please
        // if statements in attributes get automatic closing in some cases
        // we shouldn't be handling it any differently.
        let value = AttributeValue::parse(content)?;

        let comma = content.parse::<Token![,]>().ok();

        let attr = Attribute {
            name,
            value,
            modifiers,
            colon,
            comma,
            el_name: None,
        };

        Ok(attr)
    }
}

impl Attribute {
    /// Create a new attribute from a name and value
    pub fn from_raw(name: AttributeName, value: AttributeValue) -> Self {
        Self {
            name,
            colon: Default::default(),
            value,
            modifiers: EventModifiers::default(),
            comma: Default::default(),
            el_name: None,
        }
    }

    pub fn span(&self) -> proc_macro2::Span {
        self.name.span()
    }

    pub fn as_static_str_literal(&self) -> Option<(&AttributeName, &IfmtInput)> {
        match &self.value {
            AttributeValue::AttrLiteral(lit) => match &lit {
                HotLiteral::Fmted(input) if input.is_static() => Some((&self.name, input)),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn is_static_str_literal(&self) -> bool {
        self.as_static_str_literal().is_some()
    }

    pub fn rendered_as_dynamic_attr(&self) -> TokenStream2 {
        // Shortcut out with spreads
        if let AttributeName::Spread(_) = self.name {
            let AttributeValue::AttrExpr(expr) = &self.value else {
                unreachable!("Spread attributes should always be expressions")
            };
            return quote_spanned! { expr.span() => {#expr}.into_boxed_slice() };
        }

        let attribute = |name: &AttributeName| match name {
            AttributeName::BuiltIn(_) | AttributeName::Custom(_) => {
                let name = name.resolved();
                quote! { #name }
            }
            AttributeName::Spread(_) => unreachable!("Spread attributes are handled elsewhere"),
        };

        let ns = || quote! { None };

        let volatile = || quote! { false };

        let attributes = {
            let value = &self.value;
            let is_not_event = !self.name.is_likely_event();

            match &self.value {
                AttributeValue::AttrLiteral(_)
                | AttributeValue::AttrExpr(_)
                | AttributeValue::Shorthand(_)
                | AttributeValue::IfExpr { .. }
                    if is_not_event =>
                {
                    let name = &self.name;
                    let ns = ns();
                    let volatile = volatile();
                    let attribute = attribute(name);
                    let value = quote! { #value };

                    quote! {
                        Box::new([
                            dioxus_vdom::Attribute::new(
                                #attribute,
                                #value,
                                #ns,
                                #volatile
                            )
                        ])
                    }
                }
                AttributeValue::EventTokens(_)
                | AttributeValue::AttrExpr(_)
                | AttributeValue::Shorthand(_) => {
                    let (tokens, span) = match &self.value {
                        AttributeValue::EventTokens(tokens) => {
                            (tokens.to_token_stream(), tokens.span())
                        }
                        AttributeValue::AttrExpr(tokens) => {
                            (tokens.to_token_stream(), tokens.span())
                        }
                        AttributeValue::Shorthand(ident) => (ident.to_token_stream(), ident.span()),
                        _ => unreachable!(),
                    };
                    match &self.name {
                        AttributeName::BuiltIn(name) => {
                            let (method, options) = self.event_handler_call(name);
                            quote_spanned! { span =>
                                ::std::vec::Vec::<dioxus_vdom::Attribute>::new()
                                    .#method(#options #tokens)
                                    .into_boxed_slice()
                            }
                        }
                        AttributeName::Custom(_) => unreachable!("Handled elsewhere in the macro"),
                        AttributeName::Spread(_) => unreachable!("Handled elsewhere in the macro"),
                    }
                }
                AttributeValue::IfExpr(_) | AttributeValue::AttrLiteral(_) => {
                    unreachable!("event attributes must be handlers")
                }
            }
        };

        attributes.to_token_stream()
    }

    pub fn can_be_shorthand(&self) -> bool {
        if !self.modifiers.is_empty() {
            return false;
        }
        // If it's a shorthand...
        if matches!(self.value, AttributeValue::Shorthand(_)) {
            return true;
        }

        // Or if it is a builtin attribute with a single ident value
        if let (AttributeName::BuiltIn(name), AttributeValue::AttrExpr(expr)) =
            (&self.name, &self.value)
            && let Ok(Expr::Path(path)) = expr.as_expr()
            && path.path.get_ident() == Some(name)
        {
            return true;
        }

        false
    }
}

impl Attribute {
    pub(crate) fn event_handler_call(&self, method: &Ident) -> (Ident, Option<TokenStream2>) {
        if self.modifiers.is_empty() {
            return (event_handler_method(method, &self.value), None);
        }

        let suffix = if self.value.is_inline_event_closure() {
            "with_explicit_closure_and_options"
        } else {
            "with_options"
        };
        let passive = self.modifiers.passive.is_some();
        let capture = self.modifiers.capture.is_some();
        (
            format_ident!("{method}_{suffix}", span = method.span()),
            Some(quote! { dioxus_vdom::ListenerOptions { passive: #passive, capture: #capture }, }),
        )
    }
}

/// Pick the builder method used to attach an event handler.
///
/// Inline closures use the hidden `_with_explicit_closure` variant whose explicit
/// `FnMut(Event<Data>) -> _` signature gives the closure parameter a known type, so the user
/// does not need to annotate it. Any other value uses the plain event method, which accepts
/// listeners, callbacks, and closures alike.
pub(crate) fn event_handler_method(method: &Ident, value: &AttributeValue) -> Ident {
    if value.is_inline_event_closure() {
        format_ident!("{}_with_explicit_closure", method, span = method.span())
    } else {
        method.clone()
    }
}

fn event_tokens_are_inline_closure(tokens: &TokenStream2) -> bool {
    if syn::parse2::<ExprClosure>(tokens.to_token_stream()).is_ok() {
        return true;
    }

    let Ok(block) = syn::parse2::<ExprBlock>(tokens.to_token_stream()) else {
        return false;
    };

    let mut block = &block;
    loop {
        match block.block.stmts.last() {
            Some(Stmt::Expr(Expr::Closure(_), _)) => return true,
            Some(Stmt::Expr(Expr::Block(b), _)) => {
                block = b;
            }
            _ => return false,
        }
    }
}

#[derive(PartialEq, Eq, Clone, Debug, Hash)]
pub enum AttributeName {
    Spread(Token![..]),

    /// an attribute in the form of `name: value`
    BuiltIn(Ident),

    /// an attribute in the form of `"name": value` - notice that the name is a string literal
    /// this is to allow custom attributes in the case of missing built-in attributes
    ///
    /// we might want to change this one day to be ticked or something and simply a boolean
    Custom(LitStr),
}

impl AttributeName {
    pub(crate) fn resolved(&self) -> String {
        match self {
            Self::BuiltIn(ident) => {
                let raw_name = ident.to_string();
                raw_name.strip_prefix("r#").unwrap_or(&raw_name).to_string()
            }
            Self::Custom(lit) => lit.value(),
            Self::Spread(_) => unreachable!("spread attributes do not have static metadata"),
        }
    }

    pub(crate) fn is_likely_event(&self) -> bool {
        matches!(self, Self::BuiltIn(ident) if ident.to_string().starts_with("on"))
    }

    pub fn is_likely_key(&self) -> bool {
        matches!(self, Self::BuiltIn(ident) if ident == "key")
    }

    pub fn span(&self) -> proc_macro2::Span {
        match self {
            Self::Custom(lit) => lit.span(),
            Self::BuiltIn(ident) => ident.span(),
            Self::Spread(dots) => dots.span(),
        }
    }
}

impl Display for AttributeName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Custom(lit) => write!(f, "{}", lit.value()),
            Self::BuiltIn(ident) => write!(f, "{}", ident),
            Self::Spread(_) => write!(f, ".."),
        }
    }
}

impl ToTokens for AttributeName {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        match self {
            Self::Custom(lit) => lit.to_tokens(tokens),
            Self::BuiltIn(ident) => ident.to_tokens(tokens),
            Self::Spread(dots) => dots.to_tokens(tokens),
        }
    }
}

// ..spread attribute
#[derive(PartialEq, Eq, Clone, Debug, Hash)]
pub struct Spread {
    pub(crate) dots: Token![..],
    pub expr: Expr,
    pub(crate) comma: Option<Token![,]>,
}

impl Spread {
    pub fn span(&self) -> proc_macro2::Span {
        self.dots.span()
    }
}

#[derive(PartialEq, Eq, Clone, Debug, Hash)]
pub enum AttributeValue {
    /// Just a regular shorthand attribute - an ident. Makes our parsing a bit more opaque.
    /// attribute,
    Shorthand(Ident),

    /// Any attribute that's a literal. These get hotreloading super powers
    ///
    /// attribute: "value"
    /// attribute: bool,
    /// attribute: 1,
    AttrLiteral(HotLiteral),

    /// A series of tokens that represent an event handler
    ///
    /// We use a special type here so we can get autocomplete in the closure using partial expansion.
    /// We also do some extra wrapping for improved type hinting since rust sometimes has trouble with
    /// generics and closures.
    EventTokens(PartialClosure),

    /// Conditional expression
    ///
    /// attribute: if bool { "value" } else if bool { "other value" } else { "default value" }
    ///
    /// Currently these don't get hotreloading super powers, but they could, depending on how far
    /// we want to go with it
    IfExpr(IfAttributeValue),

    /// attribute: some_expr
    /// attribute: {some_expr} ?
    AttrExpr(PartialExpr),
}

impl Parse for AttributeValue {
    fn parse(content: ParseStream) -> syn::Result<Self> {
        // Attempt to parse the unterminated if statement
        if content.peek(Token![if]) {
            return Ok(Self::IfExpr(content.parse::<IfAttributeValue>()?));
        }

        // Use the move and/or bars as an indicator that we have an event handler
        if content.peek(Token![move]) || content.peek(Token![|]) {
            let value = content.parse()?;
            return Ok(AttributeValue::EventTokens(value));
        }

        if content.peek(LitStr)
            || content.peek(LitBool)
            || content.peek(LitFloat)
            || content.peek(LitInt)
        {
            let fork = content.fork();
            _ = fork.parse::<Lit>().unwrap();

            if content.peek2(Token![,]) || fork.is_empty() {
                let value = content.parse()?;
                return Ok(AttributeValue::AttrLiteral(value));
            }
        }

        let value = content.parse::<PartialExpr>()?;
        Ok(AttributeValue::AttrExpr(value))
    }
}

impl ToTokens for AttributeValue {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self {
            Self::Shorthand(ident) => ident.to_tokens(tokens),
            Self::AttrLiteral(ifmt) => ifmt.to_tokens(tokens),
            Self::IfExpr(if_expr) => if_expr.to_tokens(tokens),
            Self::AttrExpr(expr) => expr.to_tokens(tokens),
            Self::EventTokens(closure) => closure.to_tokens(tokens),
        }
    }
}

impl AttributeValue {
    pub fn span(&self) -> proc_macro2::Span {
        match self {
            Self::Shorthand(ident) => ident.span(),
            Self::AttrLiteral(ifmt) => ifmt.span(),
            Self::IfExpr(if_expr) => if_expr.span(),
            Self::AttrExpr(expr) => expr.span(),
            Self::EventTokens(closure) => closure.span(),
        }
    }

    fn is_inline_event_closure(&self) -> bool {
        match self {
            Self::EventTokens(_) => true,
            Self::AttrExpr(expr) => event_tokens_are_inline_closure(&expr.to_token_stream()),
            Self::Shorthand(_) | Self::AttrLiteral(_) | Self::IfExpr(_) => false,
        }
    }
}

/// A if else chain attribute value
#[derive(PartialEq, Eq, Clone, Debug, Hash)]
pub struct IfAttributeValue {
    pub if_expr: ExprIf,
    pub then_value: Box<AttributeValue>,
    pub else_value: Option<Box<AttributeValue>>,
}

impl IfAttributeValue {
    /// Convert the if expression to an expression that returns a string. If the unterminated case is hit, it returns an empty string
    pub(crate) fn quote_as_string(&self, diagnostics: &mut Diagnostics) -> Expr {
        let mut expression = quote! {};
        let mut current_if_value = self;

        let mut non_string_diagnostic = |span: proc_macro2::Span| -> Expr {
            Element::add_merging_non_string_diagnostic(diagnostics, span);
            parse_quote! { ::std::string::String::new() }
        };

        loop {
            let AttributeValue::AttrLiteral(lit) = current_if_value.then_value.as_ref() else {
                return non_string_diagnostic(current_if_value.span());
            };

            let HotLiteral::Fmted(HotReloadFormattedSegment {
                formatted_input: new,
                ..
            }) = &lit
            else {
                return non_string_diagnostic(current_if_value.span());
            };

            let condition = &current_if_value.if_expr.cond;
            expression.extend(quote! {
                if #condition {
                    #new.to_string()
                } else
            });
            match current_if_value.else_value.as_deref() {
                // If the else value is another if expression, then we need to continue the loop
                Some(AttributeValue::IfExpr(else_value)) => {
                    current_if_value = else_value;
                }
                // If the else value is a literal, then we need to append it to the expression and break
                Some(AttributeValue::AttrLiteral(lit)) => {
                    if let HotLiteral::Fmted(new) = &lit {
                        let fmted = &new.formatted_input;
                        expression.extend(quote! { { #fmted.to_string() } });
                        break;
                    } else {
                        return non_string_diagnostic(current_if_value.span());
                    }
                }
                // If it is the end of the if expression without an else, then we need to append the default value and break
                None => {
                    expression.extend(quote! { { ::std::string::String::new() } });
                    break;
                }
                _ => {
                    return non_string_diagnostic(current_if_value.else_value.span());
                }
            }
        }

        parse_quote! {
            {
                #expression
            }
        }
    }

    fn span(&self) -> Span {
        self.if_expr.span()
    }

    fn is_terminated(&self) -> bool {
        match &self.else_value {
            Some(attribute) => match attribute.as_ref() {
                AttributeValue::IfExpr(if_expr) => if_expr.is_terminated(),
                _ => true,
            },
            None => false,
        }
    }

    fn contains_expression(&self) -> bool {
        fn attribute_value_contains_expression(expr: &AttributeValue) -> bool {
            match expr {
                AttributeValue::IfExpr(if_expr) => if_expr.contains_expression(),
                AttributeValue::AttrLiteral(_) => false,
                _ => true,
            }
        }

        attribute_value_contains_expression(&self.then_value)
            || self
                .else_value
                .as_deref()
                .is_some_and(attribute_value_contains_expression)
    }

    fn parse_attribute_value_from_block(block: &Block) -> syn::Result<Box<AttributeValue>> {
        let stmts = &block.stmts;

        if stmts.len() != 1 {
            return Err(syn::Error::new(
                block.span(),
                "Expected a single statement in the if block",
            ));
        }

        // either an ifmt or an expr in the block
        let stmt = &stmts[0];

        // Either it's a valid ifmt or an expression
        match stmt {
            syn::Stmt::Expr(exp, None) => {
                // Try parsing the statement as an IfmtInput by passing it through tokens
                let value: Result<HotLiteral, syn::Error> = syn::parse2(exp.to_token_stream());
                Ok(match value {
                    Ok(res) => Box::new(AttributeValue::AttrLiteral(res)),
                    Err(_) => Box::new(AttributeValue::AttrExpr(PartialExpr::from_expr(exp))),
                })
            }
            _ => Err(syn::Error::new(stmt.span(), "Expected an expression")),
        }
    }

    fn to_tokens_with_terminated(
        &self,
        tokens: &mut TokenStream2,
        terminated: bool,
        contains_expression: bool,
    ) {
        let IfAttributeValue {
            if_expr,
            then_value,
            else_value,
            ..
        } = self;

        // Quote an attribute value and convert the value to a string if it is formatted
        // We always quote formatted segments as strings inside if statements so they have a consistent type
        // This fixes https://github.com/DioxusLabs/dioxus/issues/2997
        fn quote_attribute_value_string(
            value: &AttributeValue,
            contains_expression: bool,
        ) -> TokenStream2 {
            if let AttributeValue::AttrLiteral(HotLiteral::Fmted(fmted)) = value {
                if let Some(str) = fmted.to_static().filter(|_| contains_expression) {
                    // If this is actually a static string, the user may be using a static string expression in another branch
                    // use into to convert the string to whatever the other branch is using
                    quote! {
                        {
                            #[allow(clippy::useless_conversion)]
                            #str.into()
                        }
                    }
                } else {
                    quote! { #value.to_string() }
                }
            } else {
                value.to_token_stream()
            }
        }

        let then_value = quote_attribute_value_string(then_value, contains_expression);

        let then_value = if terminated {
            quote! { #then_value }
        }
        // Otherwise we need to return an Option and a None if the else value is None
        else {
            quote! { Some(#then_value) }
        };

        let else_value = match else_value.as_deref() {
            Some(AttributeValue::IfExpr(else_value)) => {
                let mut tokens = TokenStream2::new();
                else_value.to_tokens_with_terminated(&mut tokens, terminated, contains_expression);
                tokens
            }
            Some(other) => {
                let other = quote_attribute_value_string(other, contains_expression);
                if terminated {
                    other
                } else {
                    quote_spanned! { other.span() => Some(#other) }
                }
            }
            None => quote! { None },
        };

        let condition = &if_expr.cond;
        tokens.append_all(quote_spanned! { if_expr.span()=>
            if #condition {
                #then_value
            } else {
                #else_value
            }
        });
    }
}

impl Parse for IfAttributeValue {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let if_expr = input.parse::<ExprIf>()?;

        let stmts = &if_expr.then_branch.stmts;

        if stmts.len() != 1 {
            return Err(syn::Error::new(
                if_expr.then_branch.span(),
                "Expected a single statement in the if block",
            ));
        }

        // Parse the then branch into a single attribute value
        let then_value = Self::parse_attribute_value_from_block(&if_expr.then_branch)?;

        // If there's an else branch, parse it as a single attribute value or an if expression
        let else_value = match if_expr.else_branch.as_ref() {
            Some((_, else_branch)) => {
                // The else branch if either a block or another if expression
                let attribute_value = match else_branch.as_ref() {
                    // If it is a block, then the else is terminated
                    Expr::Block(block) => Self::parse_attribute_value_from_block(&block.block)?,
                    // Otherwise try to parse it as an if expression
                    _ => Box::new(syn::parse2(else_branch.to_token_stream())?),
                };
                Some(attribute_value)
            }
            None => None,
        };

        Ok(Self {
            if_expr,
            then_value,
            else_value,
        })
    }
}

impl ToTokens for IfAttributeValue {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        // If the if expression is terminated, we can just return the then value
        let terminated = self.is_terminated();
        let contains_expression = self.contains_expression();
        self.to_tokens_with_terminated(tokens, terminated, contains_expression)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;
    use syn::parse2;

    #[test]
    fn event_listener_modifiers() {
        for (tokens, passive, capture) in [
            (quote!(onwheel: passive |e| {}), true, false),
            (quote!(onwheel: capture |e| {}), false, true),
            (quote!(onwheel: passive capture move |e| {}), true, true),
            (
                quote!(onwheel: capture passive async move |e| {}),
                true,
                true,
            ),
            (quote!(onwheel: passive handle_wheel), true, false),
            (quote!(onwheel: capture { handle_wheel }), false, true),
            (quote!(onwheel: passive), false, false),
            (quote!(onwheel: passive,), false, false),
            (quote!(onwheel: passive()), false, false),
            (quote!(onwheel: passive::callback), false, false),
            (quote!(onwheel: passive.callback), false, false),
            (quote!(onwheel: passive | other), false, false),
            (quote!(class: passive | other), false, false),
        ] {
            let attr: Attribute = parse2(tokens.clone()).unwrap();
            assert_eq!(attr.modifiers.passive.is_some(), passive, "{tokens}");
            assert_eq!(attr.modifiers.capture.is_some(), capture, "{tokens}");
        }
    }

    #[test]
    fn duplicate_event_listener_modifier() {
        for tokens in [
            quote!(onwheel: passive passive),
            quote!(onwheel: capture passive capture |_| {}),
        ] {
            let error = parse2::<Attribute>(tokens).unwrap_err();
            assert!(error.to_string().contains("duplicate listener modifier"));
        }
    }

    #[test]
    fn parse_attrs() {
        let _parsed: Attribute = parse2(quote! { name: "value" }).unwrap();
        let _parsed: Attribute = parse2(quote! { name: value }).unwrap();
        let _parsed: Attribute = parse2(quote! { name: "value {fmt}" }).unwrap();
        let _parsed: Attribute = parse2(quote! { name: 123 }).unwrap();
        let _parsed: Attribute = parse2(quote! { name: false }).unwrap();
        let _parsed: Attribute = parse2(quote! { "custom": false }).unwrap();
        let _parsed: Attribute = parse2(quote! { prop: "blah".to_string() }).unwrap();

        // with commas
        let _parsed: Attribute = parse2(quote! { "custom": false, }).unwrap();
        let _parsed: Attribute = parse2(quote! { name: false, }).unwrap();

        // with if chains
        let parsed: Attribute = parse2(quote! { name: if true { "value" } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::IfExpr(_)));
        let parsed: Attribute =
            parse2(quote! { name: if true { "value" } else { "other" } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::IfExpr(_)));
        let parsed: Attribute =
            parse2(quote! { name: if true { "value" } else if false { "other" } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::IfExpr(_)));

        // with shorthand
        let _parsed: Attribute = parse2(quote! { name }).unwrap();
        let _parsed: Attribute = parse2(quote! { name, }).unwrap();

        // Events - make sure they get partial expansion
        let parsed: Attribute = parse2(quote! { onclick: |e| {} }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
        let parsed: Attribute = parse2(quote! { onclick: |e| { "value" } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
        let parsed: Attribute = parse2(quote! { onclick: |e| { value. } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
        let parsed: Attribute = parse2(quote! { onclick: move |e| { value. } }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
        let parsed: Attribute = parse2(quote! { onclick: move |e| value }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
        let parsed: Attribute = parse2(quote! { onclick: |e| value, }).unwrap();
        assert!(matches!(parsed.value, AttributeValue::EventTokens(_)));
    }

    #[test]
    fn event_handler_method_uses_parsed_event_tokens() {
        let method = format_ident!("onclick");

        let parsed: Attribute = parse2(quote! { onclick: |e| {} }).unwrap();
        assert_eq!(
            event_handler_method(&method, &parsed.value),
            format_ident!("onclick_with_explicit_closure")
        );

        let parsed: Attribute = parse2(quote! { onclick: { |e| {} } }).unwrap();
        assert_eq!(
            event_handler_method(&method, &parsed.value),
            format_ident!("onclick_with_explicit_closure")
        );

        let parsed: Attribute = parse2(quote! { onclick: callback }).unwrap();
        assert_eq!(event_handler_method(&method, &parsed.value), method);
    }

    #[test]
    fn merge_attrs() {
        let _a: Attribute = parse2(quote! { class: "value1" }).unwrap();
        let _b: Attribute = parse2(quote! { class: "value2" }).unwrap();

        let _b: Attribute = parse2(quote! { class: "value2 {something}" }).unwrap();
        let _b: Attribute = parse2(quote! { class: if value { "other thing" } }).unwrap();
        let _b: Attribute = parse2(quote! { class: if value { some_expr } }).unwrap();

        let _b: Attribute = parse2(quote! { class: if value { "some_expr" } }).unwrap();
        dbg!(_b);
    }

    #[test]
    fn static_literals() {
        let a: Attribute = parse2(quote! { class: "value1" }).unwrap();
        let b: Attribute = parse2(quote! { class: "value {some}" }).unwrap();

        assert!(a.is_static_str_literal());
        assert!(!b.is_static_str_literal());
    }

    #[test]
    fn partial_eqs() {
        // Basics
        let a: Attribute = parse2(quote! { class: "value1" }).unwrap();
        let b: Attribute = parse2(quote! { class: "value1" }).unwrap();
        assert_eq!(a, b);

        // Exprs
        let a: Attribute = parse2(quote! { class: var }).unwrap();
        let b: Attribute = parse2(quote! { class: var }).unwrap();
        assert_eq!(a, b);

        // Events
        let a: Attribute = parse2(quote! { onclick: |e| {} }).unwrap();
        let b: Attribute = parse2(quote! { onclick: |e| {} }).unwrap();
        let c: Attribute = parse2(quote! { onclick: move |e| {} }).unwrap();
        let d: Attribute = parse2(quote! { onclick: { |e| {} } }).unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
    }

    /// Make sure reserved keywords are parsed as attributes
    /// HTML gets annoying sometimes so we just accept them
    #[test]
    fn reserved_keywords() {
        let _a: Attribute = parse2(quote! { for: "class" }).unwrap();
        let _b: Attribute = parse2(quote! { type: "class" }).unwrap();
    }
}

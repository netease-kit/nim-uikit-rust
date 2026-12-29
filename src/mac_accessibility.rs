#![allow(unsafe_op_in_unsafe_fn, unexpected_cfgs, unused_imports, unused_mut)]

use crate::ui::targets::Target;
use cocoa::appkit::NSApplication;
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{BOOL, Class, NO, Object, Sel, YES};
use objc::{class, msg_send, sel, sel_impl};
use std::ffi::CStr;
use std::os::raw::c_char;
use std::{cell::RefCell, sync::OnceLock};

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals)]
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSAccessibilityTextFieldRole: id;
    static NSAccessibilityButtonRole: id;
}

// AppKit is confined to the main thread. A proxy never becomes first responder,
// and its values are only read after an explicit accessibility write.
#[derive(Default)]
struct Bridge {
    view: usize,
    delegate: usize,
    proxies: Vec<(Target, usize)>,
}

thread_local! {
    static BRIDGE: RefCell<Bridge> = RefCell::default();
    static EVENTS: RefCell<Vec<(usize, Option<String>)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn button_pressed(_this: &Object, _cmd: Sel, sender: id) {
    EVENTS.with_borrow_mut(|events| events.push((sender as usize, None)));
}

extern "C" fn text_field_is_attribute_settable(_this: &Object, _cmd: Sel, attribute: id) -> BOOL {
    unsafe {
        let value: *const c_char = msg_send![attribute, UTF8String];
        if value.is_null() {
            return NO;
        }
        let attribute_name = CStr::from_ptr(value).to_string_lossy();
        if attribute_name == "AXValue" { YES } else { NO }
    }
}

extern "C" fn text_field_set_value(this: &Object, _cmd: Sel, value: id, attribute: id) {
    unsafe {
        let attribute_name: *const c_char = msg_send![attribute, UTF8String];
        if !attribute_name.is_null()
            && CStr::from_ptr(attribute_name).to_string_lossy() == "AXValue"
            && value != nil
        {
            let _: () = msg_send![this, setStringValue: value];
            EVENTS.with_borrow_mut(|events| {
                events.push((
                    this as *const _ as usize,
                    Some(string_value(this as *const _ as id)),
                ))
            });
        }
    }
}

fn text_field_class() -> &'static Class {
    static CLASS: OnceLock<&'static Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut declaration = ClassDecl::new("NimUIKitAccessibleTextField", class!(NSTextField))
            .expect("failed to create accessible text field class");
        declaration.add_method(
            sel!(accessibilityIsAttributeSettable:),
            text_field_is_attribute_settable as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        declaration.add_method(
            sel!(accessibilitySetValue:forAttribute:),
            text_field_set_value as extern "C" fn(&Object, Sel, id, id),
        );
        declaration.register()
    })
}

fn bridge_class() -> &'static Class {
    static CLASS: OnceLock<&'static Class> = OnceLock::new();
    CLASS.get_or_init(|| unsafe {
        let mut declaration = ClassDecl::new("NimUIKitAccessibilityBridge", class!(NSObject))
            .expect("failed to create native accessibility bridge class");
        declaration.add_method(
            sel!(buttonPressed:),
            button_pressed as extern "C" fn(&Object, Sel, id),
        );
        declaration.register()
    })
}

fn ns_string(value: &str) -> id {
    unsafe { NSString::alloc(nil).init_str(value).autorelease() }
}

unsafe fn set_hidden(target: id, hidden: bool) {
    let value = if hidden { YES } else { NO };
    let _: () = msg_send![target, setHidden: value];
}

unsafe fn set_frame(target: id, frame: NSRect) {
    let _: () = msg_send![target, setFrame: frame];
}

unsafe fn set_accessibility_label(target: id, label: &str) {
    let _: () = msg_send![target, setAccessibilityLabel: ns_string(label)];
}

unsafe fn set_alpha(target: id) {
    // Keep the AppKit bridge in the accessibility tree without painting a
    // second visible control layer over GPUI.
    let _: () = msg_send![target, setAlphaValue: 0.0f64];
}

unsafe fn make_text_field(label: &str, placeholder: &str, bridge: id) -> id {
    let field: id = msg_send![text_field_class(), alloc];
    let field: id =
        msg_send![field, initWithFrame: NSRect::new(NSPoint::new(0., 0.), NSSize::new(1., 1.))];
    let _: () = msg_send![field, setEditable: NO];
    let _: () = msg_send![field, setSelectable: NO];
    let _: () = msg_send![field, setBezeled: NO];
    let _: () = msg_send![field, setBordered: NO];
    let _: () = msg_send![field, setDrawsBackground: NO];
    let _: () = msg_send![field, setPlaceholderString: ns_string(placeholder)];
    let _: () = msg_send![field, setAccessibilityElement: YES];
    let _: () = msg_send![field, setAccessibilityRole: NSAccessibilityTextFieldRole];
    set_accessibility_label(field, label);
    set_alpha(field);
    let _: () = msg_send![field, setTarget: bridge];
    field
}

unsafe fn make_button(label: &str, tag: isize, bridge: id) -> id {
    let button: id = msg_send![class!(NSButton), alloc];
    let button: id =
        msg_send![button, initWithFrame: NSRect::new(NSPoint::new(0., 0.), NSSize::new(1., 1.))];
    let _: () = msg_send![button, setTitle: ns_string(label)];
    let _: () = msg_send![button, setBordered: NO];
    let _: () = msg_send![button, setTransparent: YES];
    let _: () = msg_send![button, setTag: tag];
    let _: () = msg_send![button, setTarget: bridge];
    let _: () = msg_send![button, setAction: sel!(buttonPressed:)];
    let _: () = msg_send![button, setAccessibilityElement: YES];
    let _: () = msg_send![button, setAccessibilityRole: NSAccessibilityButtonRole];
    set_accessibility_label(button, label);
    set_alpha(button);
    button
}

unsafe fn main_window() -> Option<id> {
    let application = NSApplication::sharedApplication(nil);
    let main_window: id = msg_send![application, mainWindow];
    let key_window: id = msg_send![application, keyWindow];
    let window = if main_window != nil {
        main_window
    } else if key_window != nil {
        key_window
    } else {
        let windows: id = msg_send![application, windows];
        let count: usize = msg_send![windows, count];
        let mut candidate = nil;
        let mut candidate_area = 0.0f64;
        for index in 0..count {
            let current: id = msg_send![windows, objectAtIndex: index];
            let frame: NSRect = msg_send![current, frame];
            let area = frame.size.width * frame.size.height;
            if area > candidate_area {
                candidate = current;
                candidate_area = area;
            }
        }
        candidate
    };
    (window != nil).then_some(window)
}

unsafe fn string_value(target: id) -> String {
    let value: id = msg_send![target, stringValue];
    if value == nil {
        return String::new();
    }
    let value: *const c_char = msg_send![value, UTF8String];
    if value.is_null() {
        String::new()
    } else {
        CStr::from_ptr(value).to_string_lossy().into_owned()
    }
}

unsafe fn set_string_value(target: id, value: &str) {
    let _: () = msg_send![target, setStringValue: ns_string(value)];
}

unsafe fn set_enabled(target: id, enabled: bool) {
    let value = if enabled { YES } else { NO };
    let _: () = msg_send![target, setEnabled: value];
}

pub fn sync(
    targets: Vec<Target>,
    value: impl Fn(&'static str) -> String,
) -> Vec<(Target, Option<String>)> {
    BRIDGE.with_borrow_mut(|state| unsafe {
        let Some(window) = main_window() else {
            return Vec::new();
        };
        let view: id = msg_send![window, contentView];
        if view == nil {
            return Vec::new();
        }
        if state.delegate == 0 {
            let delegate: id = msg_send![bridge_class(), new];
            state.delegate = delegate as usize;
        }
        let events = EVENTS
            .take()
            .into_iter()
            .filter_map(|(sender, text)| {
                let (target, _) = state.proxies.iter().find(|(_, ptr)| *ptr == sender)?;
                (target.enabled && targets.contains(target)).then(|| (target.clone(), text))
            })
            .collect::<Vec<_>>();
        if state.view != view as usize || !state.proxies.iter().map(|(t, _)| t).eq(&targets) {
            state.view = view as usize;
            let children: id = msg_send![class!(NSMutableArray), array];
            let frame: NSRect = msg_send![view, bounds];
            let flipped: BOOL = msg_send![view, isFlipped];
            let mut old = std::mem::take(&mut state.proxies);
            for target in targets {
                let proxy = if let Some(i) = old.iter().position(|(t, _)| {
                    t.key == target.key && t.field == target.field && t.label == target.label
                }) {
                    old.swap_remove(i).1 as id
                } else {
                    let child = if target.field.is_some() {
                        make_text_field(&target.label, &target.label, state.delegate as id)
                    } else {
                        make_button(&target.label, 0, state.delegate as id)
                    };
                    let _: () =
                        msg_send![child, setAccessibilityIdentifier: ns_string(&target.key)];
                    let _: () = msg_send![view, addSubview: child];
                    let _: () = msg_send![child, release];
                    child
                };
                let b = target.bounds;
                let x = f32::from(b.left()) as f64;
                let y = if flipped == YES {
                    f32::from(b.top()) as f64
                } else {
                    frame.size.height - f32::from(b.bottom()) as f64
                };
                set_frame(
                    proxy,
                    NSRect::new(
                        NSPoint::new(x, y),
                        NSSize::new(
                            f32::from(b.size.width) as f64,
                            f32::from(b.size.height) as f64,
                        ),
                    ),
                );
                set_enabled(proxy, target.enabled);
                let _: () = msg_send![children, addObject: proxy];
                state.proxies.push((target, proxy as usize));
            }
            for (_, ptr) in old {
                let _: () = msg_send![ptr as id, removeFromSuperview];
            }
            let _: () = msg_send![view, setAccessibilityChildren: children];
            let _: () = msg_send![window, setAccessibilityChildren: children];
        }
        for (target, ptr) in &state.proxies {
            if let Some(field) = target.field
                && !events.iter().any(|(t, _)| t == target)
            {
                let text = value(field);
                if string_value(*ptr as id) != text {
                    set_string_value(*ptr as id, &text);
                }
            }
        }
        events
    })
}

/// Address the GPUI view in this process only. Defer until the current GPUI
/// update returns. No global event, cursor movement or focus change is needed.
pub fn press(target: &Target) {
    use cocoa::appkit::{NSEvent, NSEventModifierFlags, NSEventType};
    unsafe {
        let Some(window) = main_window() else { return };
        let view: id = msg_send![window, contentView];
        if view == nil || BRIDGE.with_borrow(|state| state.view != view as usize) {
            return;
        }
        let frame: NSRect = msg_send![view, bounds];
        let center = target.bounds.center();
        let location = NSPoint::new(
            f32::from(center.x) as f64,
            frame.size.height - f32::from(center.y) as f64,
        );
        let receiver: id = msg_send![view, hitTest: location];
        if receiver == nil {
            return;
        }
        let number: i64 = msg_send![window, windowNumber];
        for (kind, selector) in [
            (NSEventType::NSLeftMouseDown, sel!(mouseDown:)),
            (NSEventType::NSLeftMouseUp, sel!(mouseUp:)),
        ] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure_(
                nil, kind,location,NSEventModifierFlags::empty(),0.,number,nil,0,1,1.);
            let _: () =
                msg_send![receiver, performSelector: selector withObject: event afterDelay: 0.0f64];
        }
    }
}

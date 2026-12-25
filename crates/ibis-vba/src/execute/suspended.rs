// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Transfer dormant module variables without moving live Rc handles between threads.

use super::{Binding, Session, Slots, Type, Value, new_slot};
use crate::VbaArray;
use std::collections::BTreeMap;

type RestoreValue = Box<dyn FnOnce(&[super::ClassObject], &Session) -> Value + Send>;
struct SavedSlot {
    kind: Type,
    read_only: bool,
    auto_new: bool,
    event_connection: Option<u64>,
    read: RestoreValue,
}
type Variables = BTreeMap<String, SavedSlot>;
type Identities = BTreeMap<*const super::ClassInstance, usize>;

enum Container {
    Err,
    UserForms,
    Collection(Vec<(Option<RestoreValue>, RestoreValue)>),
    Dictionary(i32, Vec<(RestoreValue, RestoreValue)>),
}

fn capture(
    value: &Value,
    depth: usize,
    budget: &mut usize,
    ids: &Identities,
) -> Option<RestoreValue> {
    if depth > 32 {
        return None;
    }
    // Shared VBA arrays may contain the same large text buffer many
    // times. Charge for the materialized copy, including nested elements.
    let extra = match value {
        Value::Text(s) => s.len(),
        Value::Utf16(s) => s.len().checked_mul(2)?,
        Value::ByteString(s) => s.len(),
        _ => 0,
    };
    *budget = budget.checked_sub(1 + extra.div_ceil(128))?;
    macro_rules! scalar {
        ($kind:ident, $v:expr) => {{
            let v = $v.clone();
            Box::new(move |_, _| Value::$kind(v))
        }};
    }
    Some(match value {
        Value::Empty => Box::new(|_, _| Value::Empty),
        Value::Null => Box::new(|_, _| Value::Null),
        Value::Missing => Box::new(|_, _| Value::Missing),
        Value::Nothing => Box::new(|_, _| Value::Nothing),
        Value::Error(n) => scalar!(Error, n),
        Value::Byte(n) => scalar!(Byte, n),
        Value::Integer(n) => scalar!(Integer, n),
        Value::Long(n) => scalar!(Long, n),
        Value::LongLong(n) => scalar!(LongLong, n),
        Value::Single(n) => scalar!(Single, n),
        Value::Double(n) => scalar!(Double, n),
        Value::Boolean(n) => scalar!(Boolean, n),
        Value::Date(n) => scalar!(Date, n),
        Value::Currency(n) => scalar!(Currency, n),
        Value::Decimal(n) => scalar!(Decimal, n),
        Value::Text(n) => scalar!(Text, n),
        Value::Utf16(n) => scalar!(Utf16, n),
        Value::ByteString(n) => scalar!(ByteString, n),
        Value::Record(record) => {
            let ty = Type::Record(record.layout.clone());
            let fields = record
                .stored_fields()
                .map(|(index, value)| Some((index, capture(value, depth + 1, budget, ids)?)))
                .collect::<Option<Vec<_>>>()?;
            Box::new(move |objects, session| {
                let Value::Record(mut result) = Value::default_for(&ty) else {
                    unreachable!("record default")
                };
                for (index, read) in fields {
                    result.write(index, read(objects, session));
                }
                Value::Record(result)
            })
        }
        Value::Array(array) => {
            let element = array.element.clone();
            let bounds = array.bounds.clone();
            let entries = array
                .stored_entries()
                .map(|(indices, value)| {
                    Some((indices.clone(), capture(value, depth + 1, budget, ids)?))
                })
                .collect::<Option<Vec<_>>>()?;
            Box::new(move |objects, session| {
                let mut array = VbaArray::new(element, bounds);
                for (indices, read) in entries {
                    array
                        .insert(indices, read(objects, session))
                        .expect("stored array index within original bounds");
                }
                Value::Array(Box::new(array))
            })
        }
        Value::Instance(instance) => {
            let index = *ids.get(&std::rc::Rc::as_ptr(&instance.0))?;
            let contract = instance.1.as_ref().map(|view| view.name.clone());
            Box::new(move |objects, session| {
                let mut object = objects[index].clone();
                object.1 = contract.map(|name| super::InterfaceView {
                    module: session.classes[&name].module.code.clone(),
                    name,
                });
                Value::Instance(object)
            })
        }
        Value::Object(_) => return None,
    })
}

fn save(slots: &Slots, budget: &mut usize, ids: &Identities) -> Option<Variables> {
    slots
        .iter()
        .map(|(name, binding)| {
            let slot = binding.slot.try_borrow().ok()?;
            if binding.variant_reference
                || slot.param_entries.is_some()
                || slot.element.is_some()
                || slot.record_field.is_some()
                || slot.array_locks != 0
                || slot.array_iterations != 0
            {
                return None;
            }
            Some((
                name.clone(),
                SavedSlot {
                    kind: slot.kind.clone(),
                    read_only: slot.read_only,
                    auto_new: slot.auto_new,
                    // VBA events use a process-wide sequence number. Preserve
                    // the original attach order, including disconnected slots.
                    // capture rejects foreign sources and host object handles.
                    event_connection: slot.event_connection,
                    read: capture(&slot.value, 0, budget, ids)?,
                },
            ))
        })
        .collect()
}

fn restore(saved: Variables, objects: &[super::ClassObject], session: &Session) -> Slots {
    saved
        .into_iter()
        .map(
            |(
                name,
                SavedSlot {
                    kind,
                    read_only,
                    auto_new,
                    event_connection,
                    read,
                },
            )| {
                let slot = new_slot(kind, read(objects, session));
                slot.borrow_mut().read_only = read_only;
                slot.borrow_mut().auto_new = auto_new;
                slot.borrow_mut().event_connection = event_connection;
                (name, Binding::from(slot))
            },
        )
        .collect()
}

impl Session {
    /// Copy dormant state into an independently compiled instance of the same
    /// source. Callers must compare source revisions before applying the copy.
    /// Host resources and external event sources stay on their owning thread.
    pub fn suspended_variables(&self) -> Option<impl FnOnce(&mut Self) + Send + use<>> {
        if !self.open_forms.is_empty() {
            return None;
        }
        self.suspend(false)
    }

    /// Transfer a dormant project along with its loaded UserForm instances.
    /// The host must separately retain the matching designer state and verify
    /// the project sources before restoring the instance fields.
    pub fn suspended_dialog_variables(&self) -> Option<impl FnOnce(&mut Self) + Send + use<>> {
        self.suspend(true)
    }

    fn suspend(&self, containers: bool) -> Option<impl FnOnce(&mut Self) + Send + use<>> {
        // limit-ok: object graph traversal bounded by suspend budget (65_536) and MAX_CLASS_INSTANCES
        use super::{ClassInstance, ClassObject, user_forms::State};
        use std::{cell::RefCell, rc::Rc};
        if !self.input_files.is_empty()
            || !self.output_files.is_empty()
            || self.directory_search.is_some()
            || self.default_instances.values().any(|binding| {
                binding
                    .slot
                    .try_borrow()
                    .map_or(true, |slot| match &slot.value {
                        Value::Nothing | Value::Empty => false,
                        Value::Instance(object) => !self.open_forms.contains(object),
                        _ => true,
                    })
            })
        {
            return None;
        }
        let mut budget = 65_536;
        // Only numeric object indexes cross the thread boundary. Include
        // objects reachable through records, arrays, cycles and Static slots.
        let mut instances = self.open_forms.clone();
        for instance in self.objects.iter().filter_map(std::rc::Weak::upgrade) {
            if instance.form_state.is_none()
                && (self.classes.contains_key(&instance.class_name)
                    || containers
                        && (instance.collection.is_some()
                            || instance.dictionary.is_some()
                            || instance.err_object
                            || instance.user_forms_collection
                            || instance.regexp.is_some()))
            {
                instances.push(ClassObject(instance, None));
            }
        }
        let ids = instances
            .iter()
            .enumerate()
            .map(|(index, object)| (Rc::as_ptr(&object.0), index))
            .collect::<Identities>();
        let finalizers = self
            .finalizers
            .iter()
            .map(|object| ids.get(&Rc::as_ptr(&object.0)).copied())
            .collect::<Option<Vec<_>>>()?;
        let mut match_ids = BTreeMap::new();
        let mut match_data = Vec::new();
        let mut snapshots = Vec::new();
        for object in &instances {
            let instance = &object.0;
            let name = instance.class_name.clone();
            let mut is_default = false;
            let lifetime = if let Some(state) = &instance.form_state {
                let default = self.default_instances.get(&name)?.slot.try_borrow().ok()?;
                is_default =
                    matches!(&default.value, Value::Instance(current) if current == object);
                if state.get() != State::Loaded {
                    return None;
                }
                Some(instance.form_host_lifetime.try_borrow().ok()?.clone()?)
            } else {
                None
            };
            let fields = save(&*instance.fields.try_borrow().ok()?, &mut budget, &ids)?;
            let statics = instance
                .statics
                .try_borrow()
                .ok()?
                .iter()
                .map(|(key, slots)| Some((key.clone(), save(slots, &mut budget, &ids)?)))
                .collect::<Option<Vec<_>>>()?;
            let container = if let Some(items) = &instance.collection {
                let mut saved = Vec::new();
                for entry in items.try_borrow().ok()?.iter() {
                    let key = match &entry.key {
                        Some(key) => Some(capture(key, 0, &mut budget, &ids)?),
                        None => None,
                    };
                    saved.push((key, capture(&entry.value, 0, &mut budget, &ids)?));
                }
                Some(Container::Collection(saved))
            } else if let Some(dict) = &instance.dictionary {
                let dict = dict.try_borrow().ok()?;
                let mut saved = Vec::new();
                for (key, value) in &dict.entries {
                    saved.push((
                        capture(key, 0, &mut budget, &ids)?,
                        capture(value, 0, &mut budget, &ids)?,
                    ));
                }
                Some(Container::Dictionary(dict.comparison, saved))
            } else if instance.err_object {
                Some(Container::Err)
            } else if instance.user_forms_collection {
                Some(Container::UserForms)
            } else {
                None
            };
            let regexp = match &instance.regexp {
                Some(regex) => {
                    Some(regex.snapshot(&mut match_ids, &mut match_data, &mut budget)?)
                }
                None => None,
            };
            snapshots.push((
                regexp,
                container,
                instance.type_name.to_string(),
                name,
                is_default,
                instance.form_load_order.get(),
                lifetime,
                fields,
                statics,
            ));
        }
        let globals = save(&self.globals, &mut budget, &ids)?;
        let statics = self
            .statics
            .iter()
            .map(|(key, slots)| Some((key.clone(), save(slots, &mut budget, &ids)?)))
            .collect::<Option<Vec<_>>>()?;
        let seed = self.random_seed;
        let calendar = self.hijri_calendar;
        Some(move |session: &mut Self| {
            session.clear_objects();
            let mut objects = Vec::with_capacity(snapshots.len());
            // Fields and Static locals can point to Me or a later instance.
            // Allocate all identities on this thread before binding any edges.
            let mut contents = Vec::with_capacity(snapshots.len());
            let data = match_data
                .into_iter()
                .map(super::regexp::SavedMatch::restore)
                .collect::<Vec<_>>();
            for (
                regexp,
                container,
                type_name,
                name,
                is_default,
                order,
                lifetime,
                fields,
                properties,
            ) in snapshots
            {
                let module = if container.is_some() || regexp.is_some() {
                    super::Run::builtin_instance_module()
                } else {
                    session.classes[&name].module.clone()
                };
                let object = ClassObject(
                    Rc::new(ClassInstance {
                        class_name: name.clone(),
                        type_name: Rc::from(type_name),
                        module,
                        fields: RefCell::new(Slots::default()),
                        collection: matches!(container, Some(Container::Collection(_)))
                            .then(RefCell::default),
                        dictionary: matches!(container, Some(Container::Dictionary(..)))
                            .then(RefCell::default),
                        regexp: regexp.map(|snapshot| snapshot.restore(&data)),
                        user_forms_collection: matches!(container, Some(Container::UserForms)),
                        err_object: matches!(container, Some(Container::Err)),
                        form_state: lifetime.as_ref().map(|_| State::Loaded.into()),
                        form_load_order: order.into(),
                        form_host_lifetime: RefCell::new(lifetime),
                        statics: RefCell::default(),
                        owner: session.identity.clone(),
                    }),
                    None,
                );
                if let Some(regex) = &object.0.regexp {
                    regex.reconnect(&object.0);
                }
                session.objects.push(Rc::downgrade(&object.0));
                if is_default {
                    session.default_instances[&name].slot.borrow_mut().value =
                        Value::Instance(object.clone());
                }
                if object.0.form_state.is_some() {
                    session.open_forms.push(object.clone());
                }
                objects.push(object);
                contents.push((fields, properties, container));
            }
            session.finalizers = finalizers.into_iter().map(|i| objects[i].clone()).collect();
            for (form, (fields, properties, container)) in objects.iter().zip(contents) {
                match container {
                    Some(Container::Err) => session.err_object = Some(form.clone()),
                    Some(Container::UserForms) => {
                        session.user_forms_collection = Some(form.clone())
                    }
                    Some(Container::Collection(items)) => {
                        *form.0.collection.as_ref().unwrap().borrow_mut() = items
                            .into_iter()
                            .map(|(key, value)| super::CollectionEntry {
                                key: key.map(|k| k(&objects, session)),
                                value: value(&objects, session),
                            })
                            .collect();
                    }
                    Some(Container::Dictionary(mode, entries)) => {
                        let mut dict = form.0.dictionary.as_ref().unwrap().borrow_mut();
                        dict.comparison = mode;
                        dict.entries = entries
                            .into_iter()
                            .map(|(k, v)| (k(&objects, session), v(&objects, session)))
                            .collect();
                    }
                    None => {}
                }
                *form.0.fields.borrow_mut() = restore(fields, &objects, session);
                *form.0.statics.borrow_mut() = properties
                    .into_iter()
                    .map(|(key, state)| (key, restore(state, &objects, session)))
                    .collect();
            }
            session.globals = restore(globals, &objects, session);
            session.statics = statics
                .into_iter()
                .map(|(k, vars)| (k, restore(vars, &objects, session)))
                .collect();
            session.random_seed = seed;
            session.hijri_calendar = calendar;
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::parse_module;

    #[test]
    fn suspended_variables_preserve_nested_arrays_and_statics_on_another_thread() {
        let source = r#"
Private items As Variant
Sub First()
    items = Array(Array(5), 9)
    NextValue
End Sub
Sub NextValue()
    Static n As Long
    n = n + 1
    Debug.Print n, items(0)(0), items(1)
End Sub
"#;
        let mut original = parse_module(source).unwrap().load().unwrap();
        original.invoke("First", &[]).unwrap();
        let saved = original.suspended_variables().unwrap();
        let returned = std::thread::spawn(move || {
            let mut worker = parse_module(source).unwrap().load().unwrap();
            saved(&mut worker);
            assert_eq!(
                worker.invoke("NextValue", &[]).unwrap().immediate_output,
                ["2\t5\t9"]
            );
            worker.suspended_variables().unwrap()
        })
        .join()
        .unwrap();
        returned(&mut original);
        assert_eq!(
            original.invoke("NextValue", &[]).unwrap().immediate_output,
            ["3\t5\t9"]
        );
    }

    #[test]
    fn transfer_keeps_sparse_udt_arrays_and_nested_fixed_strings() {
        let source = r#"
Private Type Address
    postal As String * 4
End Type
Private Type Customer
    place As Address
    visits As Long
End Type
Private clients(1 To 20) As Customer
Sub Initialize()
    clients(7).place.postal = "JP"
    clients(7).visits = 4
End Sub
Sub Visit()
    clients(7).visits = clients(7).visits + 1
    Debug.Print clients(7).place.postal, clients(7).visits, clients(8).visits
End Sub
"#;
        let mut original = parse_module(source).unwrap().load().unwrap();
        original.invoke("Initialize", &[]).unwrap();
        let saved = original.suspended_variables().unwrap();
        std::thread::spawn(move || {
            let mut worker = parse_module(source).unwrap().load().unwrap();
            saved(&mut worker);
            worker.invoke("Visit", &[]).unwrap();
            assert_eq!(
                worker.invoke("Visit", &[]).unwrap().immediate_output,
                ["JP  \t6\t0"]
            );
        })
        .join()
        .unwrap();
        assert_eq!(
            original.invoke("Visit", &[]).unwrap().immediate_output,
            ["JP  \t5\t0"]
        );
    }

    #[test]
    fn transfer_charges_nested_text_before_cloning_it() {
        let text = crate::Value::Text("x".repeat(256));
        assert!(super::capture(&text, 0, &mut 2, &Default::default()).is_none());
        assert!(super::capture(&text, 0, &mut 3, &Default::default()).is_some());
    }

    #[test]
    fn transfers_class_cycles_array_aliases_and_termination_order() {
        fn load() -> super::Session {
            let class = parse_module(
                r#"
Public Name As String
Public Peer As Node
Private Sub Class_Initialize()
    Debug.Print "init"
End Sub
Private Sub Class_Terminate()
    Debug.Print "release", Name
End Sub
"#,
            )
            .unwrap();
            parse_module(
                r#"
Dim root As Node
Dim saved As Variant
Sub Prepare()
    Set root = New Node
    root.Name = "parent"
    Set root.Peer = New Node
    root.Peer.Name = "child"
    Set root.Peer.Peer = root
    saved = Array(root.Peer)
End Sub
Sub Verify()
    Debug.Print (saved(0) Is root.Peer), (root.Peer.Peer Is root)
    Set root.Peer.Peer = Nothing
    saved = Empty
    Set root.Peer = Nothing
    Set root = Nothing
End Sub
"#,
            )
            .unwrap()
            .load_with_classes(&[("Node", class)])
            .unwrap()
        }
        let mut original = load();
        assert_eq!(
            original.invoke("Prepare", &[]).unwrap().immediate_output,
            ["init", "init"]
        );
        let state = original.suspended_variables().unwrap();
        let output = std::thread::spawn(move || {
            let mut worker = load();
            state(&mut worker);
            worker.invoke("Verify", &[]).unwrap().immediate_output
        })
        .join()
        .unwrap();
        assert_eq!(output, ["True\tTrue", "release\tchild", "release\tparent"]);
        assert_eq!(
            original.invoke("Verify", &[]).unwrap().immediate_output,
            output
        );
    }

    #[test]
    fn interface_aliases_keep_private_dispatch_on_the_receiving_thread() {
        fn load() -> super::Session {
            let contract = parse_module("Public Function Title() As String\nEnd Function").unwrap();
            let class = parse_module(
                r#"
Implements ILabel
Private Function ILabel_Title() As String
    ILabel_Title = "interface"
End Function
Public Function Title() As String
    Title = "concrete"
End Function
"#,
            )
            .unwrap();
            parse_module(
                r#"
Private real As LabelItem
Private via As ILabel
Sub Prepare()
    Set real = New LabelItem
    Set via = real
End Sub
Sub Verify()
    Debug.Print (via Is real), via.Title(), real.Title()
End Sub
"#,
            )
            .unwrap()
            .load_with_classes(&[("ILabel", contract), ("LabelItem", class)])
            .unwrap()
        }
        let mut original = load();
        original.invoke("Prepare", &[]).unwrap();
        let state = original.suspended_variables().unwrap();
        std::thread::spawn(move || {
            let mut session = load();
            state(&mut session);
            assert_eq!(
                session.invoke("Verify", &[]).unwrap().immediate_output,
                ["True\tinterface\tconcrete"]
            );
        })
        .join()
        .unwrap();
    }

    #[test]
    fn dialog_preserves_collection_dictionary_cycles_keys_and_isolation() {
        let source = r#"
Private items As Collection
Private lookup As Object
Sub Init()
    Set items = New Collection
    Set lookup = CreateObject("Scripting.Dictionary")
    lookup.CompareMode = vbTextCompare
    items.Add lookup, "data"
    items.Add 11
    Set lookup("Loop") = items
End Sub
Sub Inspect()
    Dim a As Object, b As Object
    Set a = items("data")
    Set b = lookup("LOOP")
    Debug.Print a Is lookup, b Is items, items(2), lookup.Count
    items.Remove 2
End Sub
"#;
        let mut original = parse_module(source).unwrap().load().unwrap();
        original.invoke("Init", &[]).unwrap();
        let saved = original.suspended_dialog_variables().unwrap();
        std::thread::spawn(move || {
            let mut worker = parse_module(source).unwrap().load().unwrap();
            saved(&mut worker);
            assert_eq!(
                worker.invoke("Inspect", &[]).unwrap().immediate_output,
                ["True\tTrue\t11\t1"]
            );
        })
        .join()
        .unwrap();
        assert_eq!(
            original.invoke("Inspect", &[]).unwrap().immediate_output,
            ["True\tTrue\t11\t1"]
        );
    }

    #[test]
    fn dialog_reconnects_match_objects_without_sharing_regex_caches() {
        let source = r#"
Private re As Object, results As Object, hit As Object, groups As Object
Sub Init()
    Set re = CreateObject("VBScript.RegExp")
    re.Pattern = "^a(.)"
    re.IgnoreCase = True
    re.MultiLine = True
    re.Global = True
    Set results = re.Execute("Ax" & vbLf & "ay")
    Set hit = results(1)
    Set groups = hit.SubMatches
End Sub
Sub Inspect()
    Dim a As Object, b As Object, c As Object
    Set a = results(1)
    Set b = a.SubMatches
    Set c = re.Execute("Az" & vbLf & "aw")
    Debug.Print a Is hit, b Is groups, groups(0), c.Count
End Sub
"#;
        let mut original = parse_module(source).unwrap().load().unwrap();
        original.invoke("Init", &[]).unwrap();
        let saved = original.suspended_dialog_variables().unwrap();
        std::thread::spawn(move || {
            let mut worker = parse_module(source).unwrap().load().unwrap();
            saved(&mut worker);
            assert_eq!(
                worker.invoke("Inspect", &[]).unwrap().immediate_output,
                ["True\tTrue\ty\t2"]
            );
        })
        .join()
        .unwrap();
    }

    #[test]
    fn dialog_aliases_use_the_receiving_sessions_error_and_form_objects() {
        let source = r#"
Private lastError As Object, formsList As Object
Sub Init()
    Set lastError = Err
    Set formsList = UserForms
End Sub
Sub Inspect()
    On Error Resume Next
    Err.Raise 42
    Debug.Print lastError.Number
    Err.Clear
    Debug.Print lastError Is Err, formsList Is UserForms, formsList.Count
End Sub
"#;
        let mut original = parse_module(source).unwrap().load().unwrap();
        original.invoke("Init", &[]).unwrap();
        let saved = original.suspended_dialog_variables().unwrap();
        let mut worker = parse_module(source).unwrap().load().unwrap();
        saved(&mut worker);
        assert_eq!(
            worker.invoke("Inspect", &[]).unwrap().immediate_output,
            ["42", "True\tTrue\t0"]
        );
    }

    #[test]
    fn dialog_keeps_local_event_order_detach_and_reconnection() {
        fn load() -> super::Session {
            let publisher = parse_module(
                r#"
Public Event Ready(ByRef n As Long)
Public Sub Fire()
    Dim n As Long
    RaiseEvent Ready(n)
End Sub
"#,
            )
            .unwrap();
            let listener = parse_module(
                r#"
Private WithEvents emitter As Publisher
Private label As String
Public Sub Attach(ByVal p As Publisher, ByVal text As String)
    Set emitter = p
    label = text
End Sub
Private Sub emitter_Ready(ByRef n As Long)
    Debug.Print label, n
    n = n + 1
    If label = "B" Then Set emitter = Nothing
End Sub
"#,
            )
            .unwrap();
            parse_module(
                r#"
Private p As Publisher, a As Listener, b As Listener
Sub Init()
    Set p = New Publisher
    Set a = New Listener
    Set b = New Listener
    b.Attach p, "B"
    a.Attach p, "A"
End Sub
Sub Emit()
    p.Fire
End Sub
Sub Reconnect()
    b.Attach p, "C"
    p.Fire
End Sub
"#,
            )
            .unwrap()
            .load_with_classes(&[("Publisher", publisher), ("Listener", listener)])
            .unwrap()
        }
        let mut original = load();
        original.invoke("Init", &[]).unwrap();
        let saved = original.suspended_dialog_variables().unwrap();
        let back = std::thread::spawn(move || {
            let mut worker = load();
            saved(&mut worker);
            assert_eq!(
                worker.invoke("Emit", &[]).unwrap().immediate_output,
                ["B\t0", "A\t1"]
            );
            worker.suspended_dialog_variables().unwrap()
        })
        .join()
        .unwrap();
        back(&mut original);
        assert_eq!(
            original.invoke("Emit", &[]).unwrap().immediate_output,
            ["A\t0"]
        );
        assert_eq!(
            original.invoke("Reconnect", &[]).unwrap().immediate_output,
            ["A\t0", "C\t1"]
        );
    }

    #[test]
    fn never_transfers_live_object_references() {
        let mut session =
            parse_module("Private x As Object\nSub Main()\nSet x = New Collection\nEnd Sub")
                .unwrap()
                .load()
                .unwrap();
        session.invoke("Main", &[]).unwrap();
        assert!(session.suspended_variables().is_none());
    }
}

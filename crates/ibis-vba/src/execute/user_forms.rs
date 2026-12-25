// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use super::{
    Argument, Binding, BuiltinObject, ClassObject, Run, RuntimeError, Slots, Type, Value, declare,
    lifecycle_handler, new_slot,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Unloaded,
    Loading,
    Loaded,
    LoadingClose,
    QueryClose,
    Terminating,
}

static NEXT_FORM_LOAD: AtomicU64 = AtomicU64::new(1);

impl Run<'_> {
    pub(super) fn load_user_form(&mut self, form: ClassObject) -> Result<(), RuntimeError> {
        let Some(state) = &form.0.form_state else {
            return Err(self.fail(13, "Expected a VBA UserForm"));
        };
        if state.get() != State::Unloaded {
            return Ok(());
        }
        let owner = self.instance_session(&form)?;
        if self
            .sessions
            .iter()
            .map(|session| session.open_forms.len())
            .sum::<usize>()
            >= 256
        {
            return Err(self.fail(28, "Too many loaded UserForms"));
        }
        let mut fields = Slots::new();
        let module = Rc::clone(&form.0.module.code);
        for declaration in &module.declarations {
            declare(&mut fields, declaration)?;
        }
        *form.0.fields.borrow_mut() = fields;
        form.0.statics.borrow_mut().clear();
        let identity = NEXT_FORM_LOAD.fetch_add(1, Ordering::Relaxed);
        let lifetime = std::sync::Arc::new(());
        self.host
            .load_project_form(identity, form.class_name(), &lifetime)
            .map_err(|error| self.host_error(error))?;
        form.0.form_load_order.set(identity);
        *form.0.form_host_lifetime.borrow_mut() = Some(lifetime);
        state.set(State::Loading);
        self.sessions[owner].open_forms.push(form.clone());
        if let Some(initializer) = lifecycle_handler(&module, "userform_initialize")
            && let Err(error) = self.call_on_instance(form.clone(), initializer, Vec::new())
        {
            self.remove_user_form(owner, &form);
            return Err(error);
        }
        let requested_close = state.get() == State::LoadingClose;
        state.set(State::Loaded);
        if requested_close && !self.ended {
            self.unload_user_form(form, 1)?;
        }
        Ok(())
    }

    pub(super) fn unload_user_form(
        &mut self,
        form: ClassObject,
        close_mode: i16,
    ) -> Result<(), RuntimeError> {
        let Some(state) = &form.0.form_state else {
            return Err(self.fail(13, "Expected a VBA UserForm"));
        };
        match state.get() {
            State::Loading => {
                state.set(State::LoadingClose);
                return Ok(());
            }
            State::Loaded => {}
            _ => return Ok(()),
        }
        let owner = self.instance_session(&form)?;
        let module = Rc::clone(&form.0.module.code);
        state.set(State::QueryClose);
        if let Some(handler) = module.procedures.iter().find(|procedure| {
            procedure.external.is_none()
                && procedure.name == "userform_queryclose"
                && procedure.parameters.len() == 2
                && procedure.property.is_none()
                && procedure.param_array.is_none()
                && procedure.returns.is_none()
        }) {
            let cancel = new_slot(Type::Integer, Value::Integer(0));
            let result = self.call_on_instance(
                form.clone(),
                handler,
                vec![
                    Argument::Variable(Binding::from(Rc::clone(&cancel))),
                    Argument::Value(Value::Integer(close_mode)),
                ],
            );
            if let Err(error) = result {
                state.set(State::Loaded);
                return Err(error);
            }
            if cancel.borrow().read() != Value::Integer(0) && close_mode <= 1 {
                state.set(State::Loaded);
                return Ok(());
            }
        }
        state.set(State::Terminating);
        let terminated = if self.ended {
            Ok(Value::Empty)
        } else {
            lifecycle_handler(&module, "userform_terminate").map_or(Ok(Value::Empty), |handler| {
                self.call_on_instance(form.clone(), handler, Vec::new())
            })
        };
        self.remove_user_form(owner, &form);
        terminated.map(|_| ())
    }

    fn remove_user_form(&mut self, owner: usize, form: &ClassObject) {
        self.host.unload_project_form(form.0.form_load_order.get());
        form.0.form_host_lifetime.borrow_mut().take();
        self.sessions[owner]
            .open_forms
            .retain(|instance| instance != form);
        for session in &mut self.sessions {
            if let Some(default) = session.default_instances.get(form.class_name()) {
                let mut slot = default.slot.borrow_mut();
                if matches!(&slot.value, Value::Instance(value) if value == form) {
                    slot.value = Value::Nothing;
                }
            }
        }
        form.0.fields.borrow_mut().clear();
        form.0.statics.borrow_mut().clear();
        form.0.form_state.as_ref().unwrap().set(State::Unloaded);
    }

    pub(super) fn loaded_user_forms(&self) -> Vec<ClassObject> {
        let mut forms: Vec<_> = self
            .sessions
            .iter()
            .flat_map(|session| session.open_forms.iter().cloned())
            .collect();
        forms.sort_by_key(|instance| instance.0.form_load_order.get());
        forms
    }

    pub(super) fn user_forms_object(&mut self) -> Result<Value, RuntimeError> {
        if let Some(collection) = self.sessions[0].user_forms_collection.clone() {
            return Ok(Value::Instance(collection));
        }
        let active = std::mem::replace(&mut self.active, 0);
        let collection = self.initialize_instance(
            "userforms",
            Rc::from("UserForms"),
            Self::builtin_instance_module(),
            Some(BuiltinObject::UserForms),
        );
        self.active = active;
        if let Ok(Value::Instance(collection)) = &collection {
            self.sessions[0].user_forms_collection = Some(collection.clone());
        }
        collection
    }

    pub(super) fn invoke_designer_member(
        &mut self,
        form: ClassObject,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Option<Value>, RuntimeError> {
        let identity = form.0.form_load_order.get();
        if name == "show" {
            let [style] = self.bind_intrinsic_arguments(arguments, &["modal"])?;
            let modal = match style {
                None | Some(Value::Missing) => {
                    match self.read_designer_member(identity, "showmodal", Vec::new())? {
                        Some(Value::Boolean(modal)) => modal,
                        None => true,
                        _ => return Err(self.fail(13, "Invalid UserForm.ShowModal property")),
                    }
                }
                Some(value) => {
                    let value = self.scalar(value)?;
                    match self.coerce(value, &Type::Integer)? {
                        Value::Integer(0) => false,
                        Value::Integer(1) => true,
                        _ => return Err(self.fail(5, "Invalid UserForm.Show mode")),
                    }
                }
            };
            if !modal
                && self.modal_form.as_ref().is_some_and(|form| {
                    self.host.project_form_visible(form.0.form_load_order.get())
                })
            {
                return Err(self.fail(
                    401,
                    "Cannot show a modeless form while a modal form is displayed",
                ));
            }
            if modal && self.host.project_form_visible(identity) {
                return Err(self.fail(400, "UserForm is already visible"));
            }
            let was_visible = self.host.project_form_visible(identity);
            self.host
                .show_project_form(identity, modal)
                .map_err(|error| self.host_error(error))?;
            if modal {
                self.run_modal_form(form)?;
            } else if !was_visible && !self.host.project_form_activation_pending(identity) {
                self.form_visibility_event(form, "userform_activate")?;
            }
            return Ok(Some(Value::Empty));
        }
        let was_visible = name == "hide"
            && self.host.project_form_visible(identity)
            && !self.host.project_form_manages_focus(identity)
            && !self.host.project_form_activation_pending(identity);
        let result = self.read_designer_member(identity, name, arguments)?;
        if was_visible && !self.host.project_form_visible(identity) {
            self.form_visibility_event(form, "userform_deactivate")?;
        }
        Ok(result)
    }

    fn run_modal_form(&mut self, form: ClassObject) -> Result<(), RuntimeError> {
        let instance = form.0.form_load_order.get();
        let prior = self.modal_form.replace(form.clone());
        let visible_prior = prior
            .as_ref()
            .filter(|parent| {
                self.host
                    .project_form_visible(parent.0.form_load_order.get())
            })
            .cloned();
        let result = (|| {
            if let Some(parent) = &visible_prior {
                self.form_visibility_event(parent.clone(), "userform_deactivate")?;
            }
            if !self.ended && self.host.project_form_visible(instance) {
                self.form_visibility_event(form.clone(), "userform_activate")?;
            }
            while !self.ended && self.host.project_form_visible(instance) {
                self.tick()?;
                let close = self
                    .host
                    .wait_project_form_action(instance)
                    .map_err(|error| self.host_error(error))?;
                self.dispatch_host_events()?;
                if close && !self.ended {
                    self.unload_user_form(form.clone(), 0)?;
                }
            }
            Ok(())
        })();
        self.modal_form = prior;
        if result.is_err() && self.host.project_form_visible(instance) {
            let _ = self.host.project_form_member(instance, "hide", &[]);
        }
        let restored = if let Some(parent) = visible_prior
            && !self.ended
            && self
                .host
                .project_form_visible(parent.0.form_load_order.get())
        {
            self.form_visibility_event(parent, "userform_activate")
        } else {
            Ok(())
        };
        result.and(restored)
    }

    fn form_visibility_event(
        &mut self,
        form: ClassObject,
        event: &str,
    ) -> Result<(), RuntimeError> {
        let module = Rc::clone(&form.0.module.code);
        if let Some(handler) = lifecycle_handler(&module, event) {
            self.call_on_instance(form, handler, Vec::new())?;
        }
        Ok(())
    }

    pub(super) fn read_designer_member(
        &mut self,
        identity: u64,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Option<Value>, RuntimeError> {
        let values = if name == "controls" && !arguments.is_empty() {
            let [index] = self.bind_intrinsic_arguments(arguments, &["index"])?;
            vec![index.unwrap_or(Value::Missing)]
        } else if name == "scroll" && !arguments.is_empty() {
            let [x, y] = self.bind_intrinsic_arguments(arguments, &["actionx", "actiony"])?;
            vec![x.unwrap_or(Value::Missing), y.unwrap_or(Value::Missing)]
        } else {
            arguments
                .into_iter()
                .map(|argument| self.read_argument(argument))
                .collect::<Result<_, _>>()?
        };
        self.host
            .project_form_member(identity, name, &values)
            .map_err(|error| self.host_error(error))
    }

    pub(super) fn assign_designer_member(
        &mut self,
        identity: u64,
        name: &str,
        arguments: &[Value],
        value: Value,
    ) -> Result<bool, RuntimeError> {
        let value = if matches!(name, "tag" | "caption") {
            self.coerce(value, &Type::String)?
        } else {
            value
        };
        self.host
            .set_project_form_member(identity, name, arguments, value)
            .map_err(|error| self.host_error(error))
    }

    pub(super) fn invoke_user_forms_member(
        &mut self,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let parameter = match name {
            "add" => "name",
            "item" => "index",
            _ => {
                let values = arguments
                    .into_iter()
                    .map(|argument| self.read_argument(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                return self.user_forms_member(name, &values);
            }
        };
        let [value] = self.bind_intrinsic_arguments(arguments, &[parameter])?;
        self.user_forms_member(name, &[value.unwrap_or(Value::Missing)])
    }

    fn user_forms_member(
        &mut self,
        member: &str,
        arguments: &[Value],
    ) -> Result<Value, RuntimeError> {
        match (member, arguments) {
            ("count", []) => Ok(Value::Long(self.loaded_user_forms().len() as i32)),
            ("add", [Value::Text(name)]) => {
                let name = name.to_lowercase();
                if !self.sessions[self.active]
                    .classes
                    .get(&name)
                    .is_some_and(|entry| entry.module.user_form)
                {
                    return Err(self.fail(35, "The requested project UserForm was not found"));
                }
                self.new_instance(&name)
            }
            ("item", [index]) => {
                let Value::Long(index) = self.coerce(index.clone(), &Type::Long)? else {
                    unreachable!()
                };
                let index = usize::try_from(index)
                    .map_err(|_| self.fail(9, "UserForm index is out of range"))?;
                self.loaded_user_forms()
                    .get(index)
                    .cloned()
                    .map(Value::Instance)
                    .ok_or_else(|| self.fail(9, "UserForm index is out of range"))
            }
            ("add" | "item", [] | [Value::Missing]) => {
                Err(self.fail(449, "The UserForms member requires an argument"))
            }
            ("add", [_]) => Err(self.fail(13, "UserForms.Add requires a form name")),
            ("count" | "add" | "item", _) => Err(self.fail(450, "Invalid UserForms arguments")),
            _ => Err(self.fail(438, "Unsupported UserForms member")),
        }
    }
}

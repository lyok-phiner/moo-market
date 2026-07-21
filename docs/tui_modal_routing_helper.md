# TUI Modal Routing Helper Extraction — Phase-057

## Scope and preserved precedence

Phase-057 is a controlled, private extraction of modal-only routing from
`app_actions.rs`. It does not change physical key mapping, the `Action` enum,
modal precedence, App authority, picker/help ordering, manual-input focus
restoration, navigation, IPC, daemon behavior, generation handling, stale
results, worker lifecycle, or UI output.

The preserved routing sequence is:

```text
KeyEvent -> input::map_key_event -> Action -> App::apply
  1. stock-detail page Quit/Back precedence
  2. focused detail scroll precedence
  3. modal_route classification and App-owned commit
  4. exhaustive non-modal dispatcher
```

`input.rs` remains the only owner of physical-key and mode-precedence mapping.
`App::apply` remains the final dispatcher and main-thread writer.

## Modal inventory

| Modal | Previous route | State dependencies | Extraction risk / Phase-057 disposition |
|---|---|---|---|
| Help | `Action::ToggleHelp` directly closed picker then toggled `show_help` in `App::apply` | picker open flag; App help state | Low/medium. Extracted as a named modal route while retaining the exact close-picker-before-toggle commit order. |
| Group picker | `OpenPicker`, `PickerApply`, `PickerCancel` arms in `App::apply` delegated to `app_group_picker.rs` | picker state, current group, reload/group activation follow-on behavior | Medium. Classification/dispatch extracted only; existing picker methods retain all behavior and generation-fenced activation remains outside the helper. |
| Manual input | begin/edit/clear/submit/cancel arms delegated to `app_manual_add.rs` | input buffer, restore-focus field, membership/mutation handoff | Medium/high. Classification/dispatch extracted only; parsing, focus restoration and mutation handoff remain in the existing feature module. |
| Stock detail | Early `Quit`/`Back` page route | page origin and detail lifecycle | High. Explicitly retained before modal classification. |
| Dashboard detail scroll | Early directional/page/home/end route | detail scroll/focus/viewport | High. Explicitly retained before modal classification. |

## Extracted boundary

Private `app_modal_routing.rs` has exactly two responsibilities:

1. `modal_route(&Action) -> Option<ModalRoute>` is a pure classifier of the
   already mapped modal Actions; and
2. `App::commit_modal_route` performs App-owned transition commits by calling
   the existing picker and manual-input feature methods.

It does **not** receive `KeyEvent`, call `map_key_event`, make an IPC request,
create a worker, allocate a request ID, own a generation/fence, classify a
transport error, accept a stale result, or create a generic command framework.

The main `App::apply` method first retains page/detail precedence, then calls
the helper. Its final match stays exhaustive for all non-modal Actions and has
an explicit unreachable guard for the modal Actions already classified. This
makes the route partition visible without allowing a second state owner.

## Compatibility evidence

The existing input tests retain manual/help/picker precedence. Existing
picker/help tests retain open/cancel/navigation and close-picker-before-help
behavior. Manual-add focus tests retain mutation-pipeline handoff and focus
restoration. The new unit test proves classification covers modal Actions only;
architecture governance proves no forbidden transport/daemon/worker authority
entered the helper.

## Rollback

Rollback is a local private TUI change:

1. restore the ten modal Action arms in `app_actions.rs`;
2. remove `app_modal_routing.rs` and its private registration in `app.rs`; and
3. remove the helper-specific documentation/governance assertion if desired.

No IPC, daemon, domain, persistence, configuration, wire, or release-binary
rollback is required.

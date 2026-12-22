// Handle serialization of the event data across the IPC boundary
//
// Note that for files, we don't serialize their contents, expecting the renderer itself to handle
// reading the file contents if needed. Reading files is an async operation, and should be done lazily
// if the app needs it.

export type AppTouchEvent = TouchEvent;

export type SerializedEvent = {
  values?: SerializedFormObject[];
  value?: string;
  [key: string]: any;
};

export function serializeEvent(
  event: Event,
  target: EventTarget
): SerializedEvent {
  let contents = {};

  // merge the object into the contents
  let extend = (obj: SerializedEvent) => (contents = { ...contents, ...obj });

  if (event instanceof WheelEvent) {
    extend(serializeWheelEvent(event));
  }
  if (event instanceof MouseEvent) {
    extend(serializeMouseEvent(event));
  }
  if (event instanceof KeyboardEvent) {
    extend(serializeKeyboardEvent(event));
  }

  if (event instanceof InputEvent && event.type === "beforeinput") {
    extend({
      input_type: event.inputType,
      is_composing: event.isComposing,
      data: event.data,
    });
  }
  if (event instanceof PointerEvent) {
    extend(serializePointerEvent(event));
  }
  if (event instanceof AnimationEvent) {
    extend(serializeAnimationEvent(event));
  }
  if (event instanceof TransitionEvent) {
    extend({
      property_name: event.propertyName,
      elapsed_time: event.elapsedTime,
      pseudo_element: event.pseudoElement,
    });
  }
  if (event instanceof CompositionEvent) {
    extend({ data: event.data });
  }
  if (event instanceof DragEvent) {
    extend(serializeDragEvent(event));
  }
  if (event instanceof FocusEvent) {
    extend({});
  }
  if (event instanceof ClipboardEvent) {
    extend({
      data_transfer: serializeDataTransfer(
        event.clipboardData || new DataTransfer()
      ),
    });
  }

  if (
    event.type === "select" ||
    event.type === "selectstart" ||
    event.type === "selectionchange"
  ) {
    extend(serializeSelectionEvent(event, target));
  }

  if (event instanceof CustomEvent) {
    const detail = event.detail;
    if (detail instanceof ResizeObserverEntry) {
      extend(serializeResizeEventDetail(detail));
    } else if (detail instanceof IntersectionObserverEntry) {
      extend(serializeIntersectionEventDetail(detail));
    }
  }

  // safari is quirky and doesn't have TouchEvent
  if (typeof TouchEvent !== "undefined" && event instanceof TouchEvent) {
    extend(serializeTouchEvent(event));
  }

  // Checkboxes and radios fire plain Event instances for "input".
  if (event instanceof InputEvent || includesFormValues(event)) {
    extend(serializeInputEvent(event, target));
  }

  // If there's any files, we need to serialize them
  if (event instanceof DragEvent) {
    let files: SerializedFormObject[] = [];
    if (event.dataTransfer && event.dataTransfer.files) {
      for (let i = 0; i < event.dataTransfer.files.length; i++) {
        let file = event.dataTransfer.files[i];
        let data: SerializedFileData = {
          path: file.name,
          size: file.size,
          last_modified: file.lastModified,
          content_type: file.type,
        }
        files.push({ key: file.name, file: data });
      }
    }
    extend({ files });
  }

  if (event.type === "scroll" || event.type === "scrollend") {
    extend(serializeScrollEvent(event));
  }

  return contents;
}

function toSerializableResizeObserverSize(
  size: ResizeObserverSize,
  is_inline_width: boolean
): Object {
  return [
    is_inline_width ? size.inlineSize : size.blockSize,
    is_inline_width ? size.blockSize : size.inlineSize,
  ];
}

export function serializeResizeEventDetail(
  detail: ResizeObserverEntry
): SerializedEvent {
  let is_inline_width = true;
  if (detail.target instanceof HTMLElement) {
    let target_style = window.getComputedStyle(detail.target);
    let target_writing_mode = target_style.getPropertyValue("writing-mode");
    if (target_writing_mode !== "horizontal-tb") {
      is_inline_width = false;
    }
  }

  return {
    border_box_size:
      detail.borderBoxSize !== undefined
        ? toSerializableResizeObserverSize(
          detail.borderBoxSize[0],
          is_inline_width
        )
        : detail.contentRect,
    content_box_size:
      detail.contentBoxSize !== undefined
        ? toSerializableResizeObserverSize(
          detail.contentBoxSize[0],
          is_inline_width
        )
        : detail.contentRect,
    content_rect: detail.contentRect,
  };
}

export function serializeIntersectionEventDetail(
  detail: IntersectionObserverEntry): SerializedEvent {
  return {
    bounding_client_rect: detail.boundingClientRect,
    intersection_ratio: detail.intersectionRatio,
    intersection_rect: detail.intersectionRect,
    is_intersecting: detail.isIntersecting,
    root_bounds: detail.rootBounds,

    // math.floor removes the floating point extra such that we serialize into integer
    // this *might* become an issue longer term
    time_ms: Math.floor(Date.now() + detail.time),
  }
}

function includesFormValues(event: Event): boolean {
  return (
    event.type === "submit" ||
    event.type === "reset" ||
    event.type === "click" ||
    event.type === "change" ||
    event.type === "input"
  );
}

function serializeInputEvent(
  event: Event,
  target: EventTarget
): SerializedEvent {
  let contents: SerializedEvent = {};

  // Attempt to retrieve the values from the form
  if (target instanceof HTMLElement) {
    contents.values = extractSerializedFormValues(event, target).values;
  }
  contents.valid = isFormDataValid(event.target);

  if (event.target instanceof HTMLInputElement) {
    let target = event.target;
    let value = target.value ?? target.textContent ?? "";

    if (target.type === "checkbox") {
      value = target.checked ? "true" : "false";
    } else if (target.type === "radio") {
      value = target.value;
    }

    contents.value = value;
  }

  if (event.target instanceof HTMLTextAreaElement) {
    contents.value = event.target.value;
  }

  if (event.target instanceof HTMLSelectElement) {
    contents.value = retrieveSelectValue(event.target).join(",");
  }

  // Contenteditable / generic targets: mirror the wasm renderer, which falls
  // back to textContent for any HTMLElement that isn't a form control
  // (see packages/web/src/events/before_input.rs WebBeforeInputData::value
  // and packages/web/src/events/form.rs WebFormData::value).
  if (contents.value === undefined) {
    if (event.target instanceof HTMLElement) {
      contents.value = event.target.textContent ?? "";
    } else {
      contents.value = "";
    }
  }

  return contents;
}

function serializeWheelEvent(event: WheelEvent): SerializedEvent {
  return {
    delta_x: event.deltaX,
    delta_y: event.deltaY,
    delta_z: event.deltaZ,
    delta_mode: event.deltaMode,
  };
}

function serializeTouchEvent(event: TouchEvent): SerializedEvent {
  return {
    alt_key: event.altKey,
    ctrl_key: event.ctrlKey,
    meta_key: event.metaKey,
    shift_key: event.shiftKey,
    changed_touches: serializeTouchList(event.changedTouches),
    target_touches: serializeTouchList(event.targetTouches),
    touches: serializeTouchList(event.touches),
  };
}

function serializePointerEvent(event: PointerEvent): SerializedEvent {
  return {
    alt_key: event.altKey,
    button: event.button,
    buttons: event.buttons,
    client_x: event.clientX,
    client_y: event.clientY,
    ctrl_key: event.ctrlKey,
    meta_key: event.metaKey,
    page_x: event.pageX,
    page_y: event.pageY,
    screen_x: event.screenX,
    screen_y: event.screenY,
    shift_key: event.shiftKey,
    pointer_id: event.pointerId,
    width: event.width,
    height: event.height,
    pressure: event.pressure,
    tangential_pressure: event.tangentialPressure,
    tilt_x: event.tiltX,
    tilt_y: event.tiltY,
    twist: event.twist,
    pointer_type: event.pointerType,
    is_primary: event.isPrimary,
  };
}

function serializeTouchList(touchList: TouchList) {
  const serializedTouches = [];
  for (let i = 0; i < touchList.length; i++) {
    const touch = touchList[i];
    serializedTouches.push({
      identifier: touch.identifier,
      client_x: touch.clientX,
      client_y: touch.clientY,
      page_x: touch.pageX,
      page_y: touch.pageY,
      screen_x: touch.screenX,
      screen_y: touch.screenY,
      radius_x: (touch as any).radiusX,
      radius_y: (touch as any).radiusY,
      rotation_angle: (touch as any).rotationAngle,
      force: (touch as any).force,
    });
  }
  return serializedTouches;
}

function serializeMouseEvent(event: MouseEvent): SerializedEvent {
  return {
    alt_key: event.altKey,
    button: event.button,
    buttons: event.buttons,
    client_x: event.clientX,
    client_y: event.clientY,
    ctrl_key: event.ctrlKey,
    meta_key: event.metaKey,
    offset_x: event.offsetX,
    offset_y: event.offsetY,
    page_x: event.pageX,
    page_y: event.pageY,
    screen_x: event.screenX,
    screen_y: event.screenY,
    shift_key: event.shiftKey,
  };
}

function serializeKeyboardEvent(event: KeyboardEvent): SerializedEvent {
  return {
    char_code: event.charCode,
    is_composing: event.isComposing,
    key: event.key,
    alt_key: event.altKey,
    ctrl_key: event.ctrlKey,
    meta_key: event.metaKey,
    key_code: event.keyCode,
    shift_key: event.shiftKey,
    location: event.location,
    repeat: event.repeat,
    which: event.which,
    code: event.code,
  };
}

function serializeAnimationEvent(event: AnimationEvent): SerializedEvent {
  return {
    animation_name: event.animationName,
    elapsed_time: event.elapsedTime,
    pseudo_element: event.pseudoElement,
  };
}

// Serialize a `DataTransfer` (shared by drag-and-drop and clipboard events) into the shape
// expected by the Rust `SerializedDataTransfer`.
function serializeDataTransfer(data_transfer: DataTransfer): SerializedEvent {
  let items = [];
  let files = [];
  let effect_allowed = data_transfer.effectAllowed;
  let drop_effect = data_transfer.dropEffect;

  for (let i = 0; i < data_transfer.items.length; i++) {
    let item = data_transfer.items[i];
    let data;
    if (item.kind === "string") {
      // we can only get the data if we do this synchronously
      // which is a bit sad, but oh well.
      data = data_transfer.getData(item.type);
    } else {
      data = item.getAsFile()?.name || "";
    }

    items.push({
      kind: item.kind,
      type_: item.type,
      data
    });
  }

  for (let i = 0; i < data_transfer.files.length; i++) {
    let file = data_transfer.files[i];
    files.push({
      name: file.name,
      path: file.name,
      size: file.size,
      last_modified: file.lastModified,
      content_type: file.type,
      contents: undefined, // we don't serialize contents here
    });
  }

  return {
    items,
    files,
    effect_allowed,
    drop_effect,
  };
}

function serializeDragEvent(event: DragEvent): SerializedEvent {
  return {
    mouse: {
      alt_key: event.altKey,
      ctrl_key: event.ctrlKey,
      meta_key: event.metaKey,
      shift_key: event.shiftKey,
      ...serializeMouseEvent(event),
    },
    data_transfer: serializeDataTransfer(event.dataTransfer || new DataTransfer()),
  };
}

function serializeScrollEvent(event: Event): SerializedEvent {
  let scrollLeft = 0;
  let scrollTop = 0;
  let scrollWidth = 0;
  let scrollHeight = 0;
  let clientWidth = 0;
  let clientHeight = 0;

  if (event.target instanceof Element) {
    scrollLeft = event.target.scrollLeft;
    scrollTop = event.target.scrollTop;
    scrollWidth = event.target.scrollWidth;
    scrollHeight = event.target.scrollHeight;
    clientWidth = event.target.clientWidth;
    clientHeight = event.target.clientHeight;
  } else if (event.target === document) {
    scrollLeft = window.scrollX || document.documentElement.scrollLeft;
    scrollTop = window.scrollY || document.documentElement.scrollTop;
    scrollWidth = document.documentElement.scrollWidth;
    scrollHeight = document.documentElement.scrollHeight;
    clientWidth = document.documentElement.clientWidth;
    clientHeight = document.documentElement.clientHeight;
  }

  return {
    scroll_left: scrollLeft,
    scroll_top: scrollTop,
    scroll_width: scrollWidth,
    scroll_height: scrollHeight,
    client_width: clientWidth,
    client_height: clientHeight,
  };
}

function serializeSelectionEvent(
  event: Event,
  target: EventTarget
): SerializedEvent {
  let selectionStart = null;
  let selectionEnd = null;
  let selectionDirection = null;

  const textControl = textControlTarget(target) ?? textControlTarget(event.target);
  if (textControl) {
    selectionStart = textControl.selectionStart;
    selectionEnd = textControl.selectionEnd;
    selectionDirection = textControl.selectionDirection || "none";
  }

  return {
    selection_start: selectionStart,
    selection_end: selectionEnd,
    selection_direction: selectionDirection,
  };
}

function textControlTarget(
  target: EventTarget | null
): HTMLInputElement | HTMLTextAreaElement | null {
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    return target;
  }

  return null;
}


export type SerializedFormData = {
  valid?: boolean;
  values: SerializedFormObject[];
}

export type SerializedFormObject = {
  key: string;
  text?: string;
  file?: SerializedFileData;
}
export type SerializedFileData = {
  // we store the real path of the file as the name.
  // This makes it possible to simply read the file during event handling
  path: string;
  size?: number;
  last_modified?: number;
  content_type?: string;
  contents?: string; // base64 encoded, if present. not required to br present
};

export function extractSerializedFormValues(event: Event, target: HTMLElement): SerializedFormData {
  const form = formOwner(target);
  return form && includesFormValues(event) ? retrieveFormValues(form) : { values: [] };
}

// Named controls shadow a form's own properties, so call methods through the prototype.
function formOwner(target: Element): HTMLFormElement | null {
  if (target instanceof HTMLFormElement) {
    return target;
  }
  const form = (target as { form?: unknown }).form;
  return form instanceof HTMLFormElement
    ? form
    : (Element.prototype.closest.call(target, "form") as HTMLFormElement | null);
}

// Whether the target's form (or the target itself when it has no form) satisfies its
// constraints. Unlike checkValidity(), reading :invalid does not dispatch "invalid".
function isFormDataValid(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) {
    return true;
  }
  return !Element.prototype.matches.call(formOwner(target) ?? target, ":invalid");
}

// todo: maybe encode spaces or something?
// We encode select multiple as a comma separated list which breaks... when there's commas in the values
function retrieveFormValues(form: HTMLFormElement): SerializedFormData {
  // Known side effect: constructing FormData also fires "formdata" outside submission.
  const formData = new FormData(form);
  const contents: SerializedFormObject[] = [];

  formData.forEach((value, key) => {
    if (value instanceof File) {
      let fileData: SerializedFileData = {
        path: value.name,
        size: value.size,
        last_modified: value.lastModified,
        content_type: value.type,
      };
      contents.push({ key, file: fileData });
    } else {
      contents.push({ key, text: value });
    }
  });

  return { values: contents };
}

export function retrieveSelectValue(target: HTMLSelectElement): string[] {
  // there might be multiple...
  let options = target.selectedOptions;
  let values = [];
  for (let i = 0; i < options.length; i++) {
    values.push(options[i].value);
  }
  return values;
}

export type SerializedDataTransfer = {}
export type SerializedDataTransferItem = {}

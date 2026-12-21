(function () {
    'use strict';

    // Bootstrap's `.modal` is a plain `position: fixed` element: it never leaves the CSS stacking
    // context of whatever ancestor it was rendered inside. If any ancestor sets its own `z-index`
    // (e.g. pagetop's `Intro` component, for its decorative layering), the modal's `z-index` only
    // ranks it among the elements of *that* ancestor's context, so `.modal-backdrop` -always a
    // direct child of `<body>`, added by Bootstrap itself- can end up rendering above it and
    // swallowing every click, even though `.modal`'s own `z-index` is numerically higher. Basic's
    // native `<dialog>` escapes this for free via the browser's "top layer"; Bootsier's `.modal`
    // does not, so it is moved to `<body>` here, exactly like Bootstrap already does with its own
    // backdrop.
    document.querySelectorAll('.modal.dialog').forEach(function (modal) {
        if (modal.parentElement !== document.body) {
            document.body.appendChild(modal);
        }
        // Bootstrap focuses the modal itself when shown and ignores `autofocus`, which a native
        // `<dialog>` honours (Basic): give the focus to the button that asks for it, such as
        // "Cancel" in a confirmation, so both themes behave the same.
        modal.addEventListener('shown.bs.modal', function () {
            var autofocus = modal.querySelector('[autofocus]');
            if (autofocus) { autofocus.focus(); }
        });
        // A native `<dialog>` (Basic) gives the focus back to the element that had it when it was
        // opened, but Bootstrap only to the element that opened it, and only if it can be seen:
        // a hidden button, as the one of the option that adds a new one in an `Autocomplete`,
        // would leave the focus nowhere. Bootstrap's own runs afterwards, so a visible opener
        // still gets it.
        var opener = null;
        modal.addEventListener('show.bs.modal', function () {
            opener = document.activeElement;
        });
        modal.addEventListener('hidden.bs.modal', function () {
            var focused = document.activeElement;
            var lost = !focused || focused === document.body || modal.contains(focused);
            if (opener && opener.isConnected && lost) { opener.focus(); }
            opener = null;
        });
    });

    // Closes the dialog the `dialog:close` event comes from, which any element inside it can
    // dispatch, such as the response of a form saved without reloading the page. It is the theme
    // independent way to close a `Dialog`, as `data-dialog-dismiss` is to close it with a button.
    document.addEventListener('dialog:close', function (event) {
        var modal = event.target instanceof Element && event.target.closest('.modal.dialog');
        if (modal && typeof bootstrap !== 'undefined' && bootstrap.Modal) {
            bootstrap.Modal.getOrCreateInstance(modal).hide();
        }
    });
}());

// Despliega bajo cada campo de texto con sugerencias (`form::select::Autocomplete`) las opciones
// que empiezan por lo escrito (o que lo tienen donde diga el campo), para elegirlas como en un
// desplegable, y guarda el valor de la elegida en su campo oculto. Al salir del campo sin elegir,
// toma la opción cuyo texto se ha escrito (con texto libre, sólo si tiene también sus signos y no
// se corrige cómo está escrito el que tenía); si no, según el campo, admite el texto libre, toma la
// única que queda en la lista o vuelve a lo que tenía. Con alta, la lista termina con una opción
// más, que pulsa su botón. Mientras espera la respuesta de una búsqueda para resolverlo, detiene el
// envío del formulario, y lo repite después.
//
// Sin dependencias. Las opciones de un campo que las busca fuera las pone quien atienda su evento
// `autocomplete:search` (HTMX con `pagetop-htmx`, u otro), sustituyendo su `<datalist>`; y el valor
// lo puede fijar cualquiera con el evento `autocomplete:select`. Sólo pone y quita atributos y
// clases: el aspecto lo da cada tema.
//
// Sin `if/else` cuyas ramas sólo tengan expresiones o declaraciones: el minificador del `build.rs`
// (minify-js) falla con ellos al compilar (ver `pagetop_build::minify_js()`). Se escriben con
// salidas tempranas o con `?:`.

(function () {
    "use strict";

    var SELECTOR = ".form-field-autocomplete";
    // Espera tras la última tecla antes de buscar fuera, para no buscar en cada una.
    var DELAY = 250;

    var collator = new Intl.Collator(document.documentElement.lang || undefined, {
        sensitivity: "base"
    });
    var instances = new WeakMap();
    var count = 0;

    // Letras que no se descomponen, con las que se teclean en su lugar; y la sigma final.
    var LETTERS = {
        "ß": "ss", "æ": "ae", "œ": "oe", "þ": "th", "ø": "o", "ł": "l", "đ": "d", "ð": "d",
        "ı": "i", "ħ": "h", "ŧ": "t", "ŋ": "ng", "ς": "σ"
    };

    // Texto en minúsculas, sin tildes ni otras marcas, y con un espacio entre los tramos que separa
    // `separator`. Lo común de `searchKey()` y `foldKey()`, como `folded()` de `util.rs`.
    function folded(text, separator) {
        return text
            .normalize("NFKD")
            .toLowerCase()
            .replace(/\p{M}/gu, "")
            .replace(/[ßæœþøłđðıħŧŋς]/g, function (letter) {
                return LETTERS[letter];
            })
            .split(separator)
            .filter(Boolean)
            .join(" ");
    }

    // Texto como se compara al buscar: en minúsculas, sin tildes ni otras marcas, y con un espacio
    // entre sus palabras, que separa todo lo que no es una letra o una cifra ("L'Hospitalet" es
    // "l hospitalet"). Las mismas reglas que `util::search_key()`, para que una búsqueda en el
    // servidor que la use encuentre lo mismo que el campo.
    function searchKey(text) {
        return folded(text, /[^\p{Alphabetic}\p{N}]+/u);
    }

    // Texto como se compara para saber si es el mismo que otro: como al buscar, pero con sus
    // signos, y sólo los espacios separan sus palabras ("-1" no es "1"). Las mismas reglas que
    // `util::fold_key()`.
    function foldKey(text) {
        return folded(text, /\p{White_Space}+/u);
    }

    function setup(field) {
        if (instances.has(field)) {
            return;
        }
        var input = field.querySelector('input:not([type="hidden"])');
        var hidden = field.querySelector('input[type="hidden"]');
        var popup = field.querySelector(".autocomplete-popup");
        var list = popup && popup.querySelector('[role="listbox"]');
        var message = popup && popup.querySelector(".autocomplete-message");
        var status = field.querySelector(".autocomplete-status");
        var create = field.querySelector(".autocomplete-create > *");
        if (!input || !hidden || !list || input.disabled || input.readOnly) {
            return;
        }
        // El campo oculto llega deshabilitado, para que sin el script no se envíe el valor inicial
        // con otro texto.
        hidden.disabled = false;

        var minChars = parseInt(field.getAttribute("data-min-chars"), 10);
        if (isNaN(minChars)) {
            minChars = 1;
        }
        var maxOptions = parseInt(field.getAttribute("data-max-options"), 10) || 10;
        // Dónde se busca lo escrito: `prefix`, `word-prefix` o `contains`.
        var match = field.getAttribute("data-match") || "prefix";
        var freeText = field.hasAttribute("data-free-text");
        var external = field.hasAttribute("data-external-search");
        // Cuánto se espera la respuesta de una búsqueda fuera, en milisegundos.
        var timeout = parseInt(field.getAttribute("data-search-timeout"), 10) || 5000;
        var openOnFocus = field.hasAttribute("data-open-on-focus");
        var autoHighlight = field.hasAttribute("data-auto-highlight");
        // La opción del alta, al final de la lista, con el texto de su botón. Sin texto no hay
        // nada que mostrar.
        var createLabel = create
            ? (create.getAttribute("aria-label") || create.textContent).replace(/\s+/g, " ").trim()
            : "";
        var CREATE = createLabel ? { value: "", label: createLabel, disabled: false } : null;

        // Opciones de la lista (`{ value, label, disabled, searchKey }`) y las que se muestran.
        var options = [];
        var shown = [];
        var active = -1;
        // Texto de la opción elegida, o `null` sin ninguna.
        var chosen = hidden.value ? input.value : null;
        // Lo último resuelto al salir del campo: texto, valor y mensaje de validez. Si se vuelve a
        // ese texto, se recupera sin resolverlo otra vez (también lo escrito al abrir el alta).
        var settled = { text: input.value, value: hidden.value, error: "" };
        // Lo último resuelto que valía (la opción elegida, o el campo vacío), al que vuelve el
        // campo si al salir de él hay que elegir.
        var last = settled;
        // Valor al mostrar el campo: restablecer el formulario devuelve el texto, pero no el valor.
        var initial = hidden.value;
        // Búsqueda fuera: espera tras la última tecla, texto de la última búsqueda (ninguno si su
        // respuesta no llegó a tiempo, para repetirla), el de la última enviada (el de la respuesta
        // que llegue), si falta ésta, y si hay que resolver el texto cuando llegue (`"blur"` al
        // salir del campo y `"enter"` con Intro).
        var timer = null;
        var searched = null;
        var asked = null;
        var pending = false;
        var settleOnAnswer = null;
        // Fin de la espera de la respuesta, y el envío del formulario detenido hasta resolver el
        // texto, con el botón con que se envió.
        var expiry = null;
        var holding = false;
        var submitter = null;
        // Si se piden opciones: elegir una o cerrar la lista descarta las que lleguen después.
        var suggesting = false;
        // Anuncio pendiente, que cancela el siguiente.
        var announcing = null;
        // Si el campo ha perdido el foco al cambiar de ventana, que se lo devuelve al volver.
        var away = false;

        // Un campo sin nombre ni identificador no trae el de su lista, que necesitan sus opciones.
        if (!list.id) {
            list.id = "autocomplete-list-" + ++count;
        }
        // La lista propia sustituye a la del navegador, que sólo sirve sin JavaScript.
        input.removeAttribute("list");
        input.setAttribute("role", "combobox");
        input.setAttribute("aria-autocomplete", "list");
        input.setAttribute("aria-expanded", "false");
        input.setAttribute("aria-controls", list.id);

        function readOptions() {
            var store = field.querySelector("datalist");
            options = [];
            if (!store) {
                return;
            }
            Array.prototype.forEach.call(store.querySelectorAll("option"), function (option) {
                var label = option.value;
                if (label) {
                    options.push({
                        value: option.getAttribute("data-value") || "",
                        label: label,
                        disabled: option.disabled,
                        searchKey: searchKey(label)
                    });
                }
            });
        }
        readOptions();

        function announce(text) {
            if (!status) {
                return;
            }
            // Se vacía primero para que se anuncie también un texto igual al anterior.
            clearTimeout(announcing);
            status.textContent = "";
            if (text) {
                announcing = setTimeout(function () {
                    status.textContent = text;
                }, 50);
            }
        }

        function isOpen() {
            return !popup.hidden;
        }

        function close() {
            clearTimeout(timer);
            timer = null;
            suggesting = false;
            popup.hidden = true;
            input.setAttribute("aria-expanded", "false");
            input.removeAttribute("aria-activedescendant");
            active = -1;
        }

        // Si `text` sólo tiene signos, que no empiezan ninguna palabra.
        function signsOnly(text) {
            return text.trim() !== "" && searchKey(text) === "";
        }

        // Opciones con `text` donde diga el campo: primero las que empiezan por él, y cada grupo
        // por orden alfabético. Las de una búsqueda fuera ya vienen filtradas y ordenadas. Sólo
        // signos no encuentran ninguna.
        function matches(text) {
            if (signsOnly(text)) {
                return [];
            }
            if (external) {
                return options.slice();
            }
            var key = searchKey(text);
            function starts(option) {
                return option.searchKey.indexOf(key) === 0 ? 0 : 1;
            }
            return options
                .filter(function (option) {
                    var at = option.searchKey.indexOf(key);
                    return match === "contains" ? at >= 0
                        : match === "word-prefix"
                            ? at === 0 || option.searchKey.indexOf(" " + key) >= 0
                            : at === 0;
                })
                .sort(function (a, b) {
                    return starts(a) - starts(b) || collator.compare(a.label, b.label);
                });
        }

        function show(found) {
            list.textContent = "";
            shown = found.slice(0, maxOptions);
            var note = shown.length === 0
                ? field.getAttribute("data-no-match")
                : found.length > shown.length ? field.getAttribute("data-more") : "";
            if (CREATE) {
                shown.push(CREATE);
            }
            shown.forEach(function (option, index) {
                var item = document.createElement("li");
                item.id = list.id + "-" + index;
                item.className = option === CREATE
                    ? "autocomplete-option autocomplete-option-create"
                    : "autocomplete-option";
                item.setAttribute("role", "option");
                item.setAttribute("aria-selected", "false");
                if (option.disabled) {
                    item.setAttribute("aria-disabled", "true");
                }
                item.textContent = option.label;
                list.appendChild(item);
            });
            note = note || "";
            message.textContent = note;
            message.hidden = !note;
            list.hidden = shown.length === 0;
            active = -1;
            input.removeAttribute("aria-activedescendant");
            popup.hidden = false;
            input.setAttribute("aria-expanded", "true");
            if (autoHighlight) {
                move(1);
            }
            announce(note);
        }

        // Resalta la opción `index` y la lleva a la vista, salvo con `still` (la del ratón, que ya
        // está a la vista).
        function highlight(index, still) {
            var items = list.children;
            if (active >= 0 && items[active]) {
                items[active].setAttribute("aria-selected", "false");
            }
            active = index;
            if (index < 0 || !items[index]) {
                input.removeAttribute("aria-activedescendant");
                return;
            }
            items[index].setAttribute("aria-selected", "true");
            input.setAttribute("aria-activedescendant", items[index].id);
            if (!still) {
                items[index].scrollIntoView({ block: "nearest" });
            }
        }

        // Resalta la siguiente opción que se puede elegir en la dirección `step` (1 o -1). Sin
        // ninguna resaltada, hacia arriba empieza por la última.
        function move(step) {
            var index = active < 0 && step < 0 ? 0 : active;
            for (var i = 0; i < shown.length; i++) {
                index = (index + step + shown.length) % shown.length;
                if (!shown[index].disabled) {
                    highlight(index);
                    return;
                }
            }
        }

        function setValue(value, label) {
            var changed = hidden.value !== value;
            hidden.value = value;
            chosen = value ? label : null;
            input.setCustomValidity("");
            if (changed) {
                hidden.dispatchEvent(new Event("change", { bubbles: true }));
            }
        }

        // Guarda lo resuelto, con el mensaje de validez del campo (vacío si es válido).
        function remember(error) {
            input.setCustomValidity(error);
            settled = { text: input.value, value: hidden.value, error: error };
            if (!error) {
                last = settled;
            }
        }

        // Vuelve a lo último resuelto, al dejar el texto como estaba.
        function restore() {
            setValue(settled.value, settled.text);
            input.setCustomValidity(settled.error);
        }

        function choose(option) {
            if (option === CREATE) {
                startCreate();
                return;
            }
            close();
            input.value = option.label;
            setValue(option.value, option.label);
            remember("");
        }

        // El alta: hasta que ponga en el campo la opción nueva, la opción elegida se queda, por si
        // se cancela; sin ninguna, lo escrito se queda sin valor y no vale (el campo sólo lleva el
        // aviso si no admite texto libre). El foco sigue en el campo, para que vuelva a él al
        // cerrarse el diálogo.
        function startCreate() {
            close();
            if (chosen === null) {
                remember(input.value.trim() === "" ? "" : field.getAttribute("data-invalid") || "");
            }
            create.click();
        }

        function search(text) {
            clearTimeout(timer);
            timer = null;
            searched = text;
            asked = text;
            pending = true;
            clearTimeout(expiry);
            expiry = setTimeout(expire, timeout);
            field.dispatchEvent(new CustomEvent("autocomplete:search", {
                bubbles: true,
                detail: { text: text }
            }));
        }

        // Despliega las opciones de `text`, buscándolas fuera si hace falta.
        function suggest(text) {
            clearTimeout(timer);
            timer = null;
            if (text.trim().length < minChars) {
                close();
                return;
            }
            suggesting = true;
            // Sólo signos no se buscan, y un texto ya buscado tiene su respuesta.
            if (!external || signsOnly(text) || (text === searched && !pending)) {
                show(matches(text));
                return;
            }
            timer = setTimeout(function () {
                search(text);
            }, DELAY);
        }

        // Lo escrito no lleva a una sola opción: hay que elegir. Al salir (`leaving`), el campo
        // vuelve a lo último que valía, como un desplegable; con Intro, despliega las opciones que
        // quedan y devuelve `true`, para no enviar el formulario.
        function undecided(leaving) {
            if (leaving) {
                input.value = last.text;
                setValue(last.value, last.text);
                remember("");
                return false;
            }
            suggesting = true;
            show(matches(input.value));
            return true;
        }

        // Resuelve el texto escrito al salir del campo (`leaving`) o con Intro: elige la opción con
        // ese texto o, si no hay ninguna, decide según el campo. Devuelve `true` si el formulario
        // no se debe enviar (con Intro, hay que elegir).
        function settle(leaving) {
            var text = input.value;
            if (text.trim() === "") {
                setValue("", null);
                remember("");
                return;
            }
            var key = searchKey(text);
            var same = key === "" ? [] : options.filter(function (option) {
                return option.searchKey === key;
            });
            // De ellas, las que tienen también los signos de lo escrito ("-1" no es "1"). Sin
            // ninguna, lo escrito sólo es una opción con otros signos si no vale por sí mismo.
            var foldedKey = foldKey(text);
            var alike = same.filter(function (option) {
                return foldKey(option.label) === foldedKey;
            });
            // Con texto libre, lo que ya tenía el campo escrito de otra forma ("Sótano" donde ponía
            // "sotano") es una corrección y vale tal cual, si la opción no es más que su texto: con
            // otro valor, se perdería.
            var corrected = freeText && foldKey(last.text) === foldedKey
                && alike.every(function (option) {
                    return option.value === option.label;
                });
            if (corrected) {
                return keep();
            }
            if (alike.length > 0 || freeText) {
                same = alike;
            }
            var exact = same.filter(function (option) {
                return !option.disabled;
            });
            if (exact.length === 1) {
                choose(exact[0]);
                return;
            }
            // Varias opciones con el mismo texto: hay que elegir una de ellas.
            if (exact.length > 1) {
                return undecided(leaving);
            }
            // El texto de una opción deshabilitada, o sólo signos: no se elige nada.
            if (same.length > 0 || key === "") {
                return freeText ? keep() : undecided(leaving);
            }
            // Lo que queda en la lista con lo escrito. Si sólo queda una, es la que se buscaba,
            // salvo que lo escrito valga por sí mismo (texto libre). Con varias, hay que elegir.
            var left = matches(text).filter(function (option) {
                return !option.disabled;
            });
            if (left.length === 1 && !freeText) {
                choose(left[0]);
                return;
            }
            return freeText ? keep() : undecided(leaving);
        }

        // Lo escrito vale tal cual (texto libre), sin valor.
        function keep() {
            setValue("", null);
            remember("");
            return false;
        }

        // Espera la respuesta para resolver el texto, y con ella el envío del formulario.
        function wait(resolve) {
            settleOnAnswer = resolve;
            // Hasta resolverlo no se sabe si vale: el navegador deja pasar el envío, que detiene el
            // campo.
            input.setCustomValidity("");
            if (searched !== input.value) {
                search(input.value);
            }
        }

        // Deja de esperar la respuesta para resolver el texto, y el envío que esperaba.
        function forget() {
            settleOnAnswer = null;
            holding = false;
        }

        // Repite el envío detenido mientras se resolvía el texto, salvo con `stop` (con Intro, hay
        // que elegir): con un clic en su botón, para que lo vea también quien envía desde él
        // (HTMX).
        function release(stop) {
            var send = holding && !stop && input.form;
            var button = submitter;
            holding = false;
            submitter = null;
            if (!send) {
                return;
            }
            if (button) {
                button.click();
                return;
            }
            input.form.requestSubmit();
        }

        // Sin respuesta a tiempo no se sabe qué opciones hay: el texto no vale (salvo como texto
        // libre) y, la próxima vez, se vuelve a buscar.
        function expire() {
            expiry = null;
            pending = false;
            searched = null;
            var resolve = settleOnAnswer;
            settleOnAnswer = null;
            if (resolve === "enter" || (resolve === "blur" && document.activeElement !== input)) {
                var unavailable = field.getAttribute("data-unavailable") || "";
                setValue("", null);
                input.setCustomValidity(freeText ? "" : unavailable);
                release(false);
                return;
            }
            holding = false;
        }

        input.addEventListener("input", function () {
            input.setCustomValidity("");
            // Lo escrito sustituye a lo que esperaba resolverse, y la opción resaltada es de la
            // lista de antes, que puede seguir a la vista mientras se busca la nueva.
            forget();
            highlight(-1);
            if (chosen !== null && input.value !== chosen) {
                setValue("", null);
            }
            suggest(input.value);
        });

        // Intro elige la opción resaltada (la del alta, la abre). Sin ninguna, resuelve el texto
        // antes de que el navegador envíe el formulario: sin la respuesta de una búsqueda, la
        // espera (y el envío se detiene hasta entonces); si hay que elegir, no se envía.
        function enter(event) {
            if (isOpen() && active >= 0) {
                event.preventDefault();
                choose(shown[active]);
                return;
            }
            close();
            if (input.value === settled.text) {
                restore();
                return;
            }
            if (external && searchKey(input.value) !== ""
                && (searched !== input.value || pending)) {
                wait("enter");
                return;
            }
            if (settle(false)) {
                event.preventDefault();
            }
        }

        // La flecha abajo despliega las opciones o pasa a la siguiente (con Alt, sólo despliega).
        function down(event) {
            event.preventDefault();
            if (!isOpen()) {
                suggest(input.value);
                return;
            }
            if (!event.altKey) {
                move(1);
            }
        }

        input.addEventListener("keydown", function (event) {
            // Las teclas con las que se compone un carácter (IME) son del método de entrada.
            if (event.isComposing || event.keyCode === 229) {
                return;
            }
            if (event.key === "ArrowDown") {
                down(event);
                return;
            }
            if (event.key === "Enter") {
                enter(event);
                return;
            }
            if (event.key === "ArrowUp" && isOpen()) {
                event.preventDefault();
                move(-1);
                return;
            }
            if (event.key === "Escape" && isOpen()) {
                // Cierra la lista, no el diálogo en el que esté el campo.
                event.preventDefault();
                event.stopPropagation();
                close();
            }
        });

        // Volver al campo tras salir de él cancela el envío detenido: no se repite aunque se vuelva
        // a salir antes de la respuesta. Al volver de otra ventana tras un Intro, sigue esperando.
        // Con `data-open-on-focus`, entrar en el campo sin una opción elegida despliega las
        // opciones de lo escrito, salvo al volver de otra ventana.
        input.addEventListener("focus", function () {
            if (settleOnAnswer === "blur") {
                holding = false;
                submitter = null;
            }
            if (away) {
                away = false;
                return;
            }
            if (openOnFocus && !hidden.value && !isOpen()) {
                suggest(input.value);
            }
        });

        input.addEventListener("blur", function () {
            // Al cambiar de ventana, el campo conserva el foco: no se ha salido de él.
            if (document.activeElement === input) {
                away = true;
                return;
            }
            close();
            if (input.value === settled.text) {
                restore();
                return;
            }
            // Un texto que no se ha buscado, o cuya respuesta no ha llegado, se resuelve al llegar.
            if (external && searchKey(input.value) !== ""
                && (searched !== input.value || pending)) {
                wait("blur");
                return;
            }
            settle(true);
        });

        // Al pulsar una opción el campo no pierde el foco, para no resolver el texto antes de
        // elegirla.
        popup.addEventListener("mousedown", function (event) {
            event.preventDefault();
        });
        // Como en la lista de un `select`, el ratón resalta la opción que tiene debajo, la misma
        // que resaltan las flechas. Sólo si se mueve: al bajar la lista con las flechas, las
        // opciones pasan bajo el puntero quieto y algún navegador lo notifica también.
        var pointer = "";
        list.addEventListener("mousemove", function (event) {
            var at = event.screenX + "," + event.screenY;
            if (at === pointer) {
                return;
            }
            pointer = at;
            var item = event.target.closest('[role="option"]');
            var index = item ? Array.prototype.indexOf.call(list.children, item) : -1;
            if (index < 0 || index === active || shown[index].disabled) {
                return;
            }
            highlight(index, true);
        });
        list.addEventListener("click", function (event) {
            var item = event.target.closest('[role="option"]');
            if (!item || item.getAttribute("aria-disabled") === "true") {
                return;
            }
            choose(shown[Array.prototype.indexOf.call(list.children, item)]);
        });

        // Llegan opciones nuevas cuando alguien sustituye el `<datalist>` del campo.
        new MutationObserver(function () {
            readOptions();
            if (!external) {
                return;
            }
            // Es la respuesta de la última búsqueda, aunque llegue tarde.
            searched = asked;
            pending = false;
            clearTimeout(expiry);
            expiry = null;
            // Con Intro, el campo conserva el foco; al salir, se resuelve si no se ha vuelto a él.
            var resolve = settleOnAnswer;
            settleOnAnswer = null;
            if (resolve === "enter" || (resolve === "blur" && document.activeElement !== input)) {
                release(input.value !== settled.text && settle(resolve === "blur"));
                return;
            }
            holding = false;
            if (document.activeElement !== input || !suggesting) {
                return;
            }
            if (input.value === searched) {
                show(matches(input.value));
                return;
            }
            suggest(input.value);
        }).observe(field, { childList: true });

        instances.set(field, {
            // Detiene el envío del formulario si espera la respuesta para resolver el texto, para
            // repetirlo con `button` al resolverlo.
            hold: function (button) {
                if (settleOnAnswer === null) {
                    return false;
                }
                holding = true;
                submitter = button || null;
                return true;
            },
            // Toma `value` y su texto `text`, que pasa a ser una opción más de la lista.
            select: function (value, text) {
                var store = field.querySelector("datalist");
                var known = options.some(function (option) {
                    return option.value === value && option.label === text;
                });
                if (store && value && text && !known) {
                    var option = document.createElement("option");
                    option.value = text;
                    option.setAttribute("data-value", value);
                    store.appendChild(option);
                    readOptions();
                }
                forget();
                close();
                input.value = text;
                setValue(value, text);
                remember("");
            }
        });

        if (input.form) {
            input.form.addEventListener("reset", function () {
                // El texto vuelve al inicial después del evento.
                setTimeout(function () {
                    forget();
                    close();
                    setValue(initial, input.value);
                    remember("");
                });
            });
        }

        // Un campo con `autofocus` puede tener ya el foco al llegar el script, y entonces su evento
        // `focus` no se ha visto: se despliega igual, para que no dependa de quién llegó antes.
        if (openOnFocus && input.autofocus && document.activeElement === input && !hidden.value) {
            suggest(input.value);
        }
    }

    function setupAll(root) {
        if (root.matches && root.matches(SELECTOR)) {
            setup(root);
        }
        if (root.querySelectorAll) {
            Array.prototype.forEach.call(root.querySelectorAll(SELECTOR), setup);
        }
    }

    setupAll(document);

    // Los campos que llegan después (en un fragmento que añade HTMX) se preparan al llegar.
    new MutationObserver(function (mutations) {
        mutations.forEach(function (mutation) {
            mutation.addedNodes.forEach(function (node) {
                if (node instanceof Element) {
                    setupAll(node);
                }
            });
        });
    }).observe(document.body, { childList: true, subtree: true });

    // Un envío mientras algún campo del formulario espera la respuesta de su búsqueda se detiene, y
    // lo repite el campo al resolver el texto. Antes que nadie, para que tampoco lo vea HTMX: desde
    // el clic en un botón de envío (también el que lanza Intro), porque HTMX envía desde el de un
    // botón con su propia petición sin llegar a enviar el formulario; o al enviarlo sin botón.
    function holdSubmit(event, form, button) {
        var held = false;
        Array.prototype.forEach.call(form.elements, function (element) {
            var field = element.closest(SELECTOR);
            var instance = field && instances.get(field);
            if (instance && instance.hold(button)) {
                held = true;
            }
        });
        if (held) {
            event.preventDefault();
            event.stopImmediatePropagation();
        }
    }

    document.addEventListener("click", function (event) {
        var button = event.target instanceof Element ? event.target.closest("button, input") : null;
        if (button && button.type === "submit" && button.form) {
            holdSubmit(event, button.form, button);
        }
    }, true);

    document.addEventListener("submit", function (event) {
        if (event.target instanceof HTMLFormElement) {
            holdSubmit(event, event.target, event.submitter);
        }
    }, true);

    // El valor puede llegar en el propio campo o desde cualquier elemento, con el `id` del campo de
    // texto en `detail.input` (como la respuesta de un alta en un diálogo, que lo lanza en su
    // formulario).
    document.addEventListener("autocomplete:select", function (event) {
        var detail = event.detail || {};
        var input = detail.input ? document.getElementById(detail.input) : null;
        var target = input || event.target;
        var field = target instanceof Element ? target.closest(SELECTOR) : null;
        var instance = field && instances.get(field);
        if (instance) {
            instance.select(
                detail.value == null ? "" : String(detail.value),
                detail.text == null ? "" : String(detail.text)
            );
        }
    });
})();

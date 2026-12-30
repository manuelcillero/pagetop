// Script de los listados (`ListView`). Sin dependencias: vale para HTMX o para cualquier otra
// forma de actualizar sólo una parte de la página.
//
// Anuncia a los lectores de pantalla el resumen de un listado (atributo `data-summary`, p. ej.
// "23 resultados") cuando se actualiza sin recargar la página, al filtrar, ordenar o cambiar de
// página. Un lector de pantalla no suele anunciar una zona `aria-live` que se inserta de golpe, así
// que el aviso usa una única zona creada al cargar la página, y el listado nuevo sólo le pasa su
// texto. Al cargar la página no anuncia nada.
//
// Atiende además el selector de densidad de la tabla (`.list-view-density`). Se pinta oculto,
// porque sin este script no puede cambiar nada, y aquí se muestra. Al elegir una densidad, la
// aplica a las tablas de todos los listados de la página con selector, porque es la misma para
// todos, y la recuerda en una *cookie* de sesión con el usuario para el que se pintó la página,
// que el servidor lee al pintar los listados siguientes. Si el selector lo pide (`data-save`),
// avisa además al servidor, para que una extensión la guarde en la cuenta.

(function () {
    "use strict";

    var SELECTOR = ".list-view[data-summary]";
    var REGION_ID = "list-view-status";

    // La zona se busca por su identificador cada vez: si se restaura una página del historial
    // sustituyendo el contenido del `<body>` (como hace HTMX al volver atrás), la zona creada al
    // cargar desaparece y queda la copia restaurada.
    function region() {
        var element = document.getElementById(REGION_ID);
        if (!element) {
            element = document.createElement("div");
            element.id = REGION_ID;
            element.className = "visually-hidden";
            element.setAttribute("role", "status");
            document.body.appendChild(element);
        }
        return element;
    }
    region();

    function announce(text) {
        var element = region();
        // Se vacía primero para que se anuncie también un texto igual al anterior.
        element.textContent = "";
        setTimeout(function () {
            element.textContent = text;
        }, 50);
    }

    var DENSITY = ".list-view-density";
    var OPTION = ".list-view-density-option";

    // Muestra los selectores de densidad que haya en `root`, también si lo es él mismo.
    function showDensity(root) {
        if (root.matches && root.matches(DENSITY)) {
            root.hidden = false;
        }
        root.querySelectorAll(DENSITY).forEach(function (selector) {
            selector.hidden = false;
        });
    }
    showDensity(document);

    // La tabla del listado de un selector, se pinte como se pinte dentro de él.
    function tableOf(selector) {
        var list = selector.closest(".list-view");
        return list ? list.querySelector("table.table") : null;
    }

    function chooseDensity(option) {
        var selector = option.closest(DENSITY);
        var density = option.getAttribute("data-density");
        if (!selector || !density) {
            return;
        }
        // Las clases de todas las densidades, para quitar la anterior antes de poner la elegida.
        var classes = [];
        selector.querySelectorAll(OPTION).forEach(function (other) {
            var name = other.getAttribute("data-class");
            if (name) {
                classes.push(name);
            }
        });
        var chosen = option.getAttribute("data-class");
        document.querySelectorAll(DENSITY).forEach(function (other) {
            var table = tableOf(other);
            if (table) {
                classes.forEach(function (name) {
                    table.classList.remove(name);
                });
                if (chosen) {
                    table.classList.add(chosen);
                }
            }
            other.querySelectorAll(OPTION).forEach(function (button) {
                var pressed = button.getAttribute("data-density") === density;
                button.setAttribute("aria-pressed", pressed ? "true" : "false");
            });
        });

        // El valor lleva el usuario para el que se pintó la página (vacío si es anónimo), como el
        // estado de los listados, para que no se aplique a otro usuario que entre en el mismo
        // navegador. Los dos sólo llevan cifras, letras y `:`, así que no hace falta codificarlo.
        var name = selector.getAttribute("data-cookie");
        var owner = selector.getAttribute("data-owner") || "";
        if (name) {
            var secure = name.indexOf("__Host-") === 0 || location.protocol === "https:";
            document.cookie = name + "=" + owner + ":" + density + "; Path=/; SameSite=Lax" +
                (secure ? "; Secure" : "");
        }

        // El aviso lleva la marca del usuario de la página, como cualquier envío desde ella; si la
        // sesión ha cambiado, el servidor lo rechaza. Si falla, la densidad ya se ha aplicado y
        // recordado en la sesión del navegador, así que no se avisa de nada.
        var save = selector.getAttribute("data-save");
        if (save && window.fetch) {
            fetch(save, {
                method: "POST",
                credentials: "same-origin",
                headers: {
                    "Content-Type": "application/x-www-form-urlencoded",
                    "PageTop-Expected-User": owner
                },
                body: "density=" + encodeURIComponent(density)
            }).catch(function () {});
        }
    }

    document.addEventListener("click", function (event) {
        var option = event.target instanceof Element ? event.target.closest(OPTION) : null;
        if (option && option.getAttribute("aria-pressed") !== "true") {
            chooseDensity(option);
        }
    });

    new MutationObserver(function (mutations) {
        mutations.forEach(function (mutation) {
            mutation.addedNodes.forEach(function (node) {
                if (!(node instanceof Element)) {
                    return;
                }
                showDensity(node);
                var list = node.matches(SELECTOR) ? node : node.querySelector(SELECTOR);
                if (list) {
                    announce(list.getAttribute("data-summary"));
                }
            });
        });
    }).observe(document.body, { childList: true, subtree: true });
})();

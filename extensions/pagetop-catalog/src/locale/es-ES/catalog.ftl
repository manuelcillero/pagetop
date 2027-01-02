extension-name = Catálogos
extension-description = Administración de los catálogos de la aplicación: listado, alta, edición, desactivación, borrado e historial.

# **< Permisos >************************************************************************************
permission-group = Catálogos
permission-view = Consultar { $catalog }
permission-manage = Gestionar { $catalog }

# **< Campos >**************************************************************************************
field-code = Código
field-name = Nombre
field-display-order = Orden
field-active = Activo
field-translations = Traducciones del nombre
field-translation = Traducción: { $language }

help-code = Obligatorio. Único en el catálogo y sin espacios. No se puede cambiar una vez creado.
help-code-fixed = El código no se puede cambiar una vez creado.
help-name = Obligatorio. El nombre que ven los usuarios.
# Tras cambiar el idioma predeterminado, en un registro que aún no tiene nombre en él.
help-name-missing = Todavía no tiene nombre en el idioma predeterminado; mientras tanto se muestra «{ $name }».
help-display-order = Opcional. Posición en las listas de selección: primero los números menores, también negativos. Vacío equivale a 0.
help-translations = Opcional. El nombre en otros idiomas; donde esté vacío, se usa el nombre de arriba.
help-translations-missing = El nombre en otros idiomas; donde esté vacío, se usa «{ $name }».

value-yes = Sí
value-no = No
# Un registro desactivado, que sólo se ofrece porque ya lo usa el registro que se edita.
option-inactive = { $name } (inactivo)
# Bajo el campo, con ese registro elegido.
warning-reference-inactive = «{ $name }» está inactivo. Puede guardar el registro con él; si lo cambia, elija uno activo.

# **< Listado >*************************************************************************************
filter-search = Buscar
placeholder-search = Código o nombre (* comodín)
placeholder-search-name = Nombre (* comodín)
filter-status = Estado
status-active = Activos
status-inactive = Inactivos
filter-all = Todos
status-all = Todos

col-actions = Acciones
empty-list = No hay registros.

btn-new = Nuevo
btn-view = Ver
btn-deactivate = Desactivar
btn-reactivate = Reactivar
btn-history = Historial

confirm-delete = ¿Borrar «{ $name }»? No se puede deshacer.

# **< Páginas >*************************************************************************************
title-new = Nuevo registro: { $catalog }
title-edit = Editar registro: { $catalog }
title-view = Registro: { $catalog }
title-deactivate = Desactivar registro: { $catalog }
title-reactivate = Reactivar registro: { $catalog }
title-delete = Borrar registro: { $catalog }
title-history = Historial de { $record }

# En las páginas que confirman una acción sobre un registro, en los catálogos que lo piden.
help-deactivate = El registro dejará de ofrecerse para los datos nuevos; donde ya se usa, seguirá valiendo.
help-reactivate = El registro volverá a ofrecerse para los datos nuevos.
help-delete = El registro se borrará. No se puede deshacer.

# **< Resultados >**********************************************************************************
done-created = Se ha dado de alta el registro.
done-updated = Se han guardado los cambios.
done-deactivated = Se ha desactivado el registro.
done-reactivated = Se ha reactivado el registro.
done-deleted = Se ha borrado el registro.

error-internal = No se ha podido completar la operación. Inténtelo más tarde.
error-not-found = El registro no existe.
error-duplicate = Ya hay otro registro con el mismo valor en { $field1 }.
error-duplicate-combination = Ya hay otro registro con la misma combinación de { $count ->
    [2] { $field1 } y { $field2 }
   *[other] { $field1 }, { $field2 } y { $field3 }
}.
error-duplicate-any = Ya hay otro registro con alguno de estos valores.
error-not-a-decimal = { $field } debe ser un número.
error-invalid-characters = { $field } tiene caracteres que no se pueden guardar.
error-conflict = Otra persona ha cambiado este registro desde que lo abrió. Estos son los valores actuales; vuelva a hacer sus cambios.
error-conflict-review = Otra persona ha cambiado este registro desde que lo abrió. Revise sus valores actuales antes de continuar.
error-language-changed = El idioma predeterminado ha cambiado desde que abrió el formulario, así que no se ha guardado nada. Vuelva a hacer sus cambios.
error-unchanged = No ha cambiado ningún valor: no hay nada que guardar.
error-already-active = El registro ya está activo.
error-already-inactive = El registro ya está inactivo.
error-lock-conflict = Se estaba guardando otro cambio a la vez. Vuelva a intentarlo.
error-in-use = El registro está en uso y no se puede borrar. Puede desactivarlo.
error-required = { $field } es obligatorio.
error-too-long = { $field } admite como mucho { $max } caracteres.
error-code-spaces = El código no puede tener espacios.
error-not-a-number = { $field } debe ser un número entero.
error-out-of-range = { $field } está fuera del intervalo permitido.
error-invalid-option = { $field } tiene un valor no permitido.
error-not-a-date = { $field } no es una fecha válida: use el formato { $format }.
error-parent-scope = { $field } debe tener el mismo valor de { $scope } que este registro.
error-parent-cycle = { $field } no puede ser el propio registro ni uno que dependa de él.
error-parent-inactive = { $field }: el registro elegido está inactivo; reactívelo antes.
error-reference-inactive = { $field }: el registro elegido está inactivo; reactívelo o elija otro antes.
error-missing-reference = El registro se refiere a otro que no existe.
error-scope-children = No se puede cambiar { $scope } mientras otros registros dependan de éste: cámbielos de superior antes.
error-has-children = { $count ->
    [one] Hay un registro activo que depende de éste: desactívelo o cámbielo de superior antes.
   *[other] Hay { $count } registros activos que dependen de éste: desactívelos o cámbielos de superior antes.
}

# **< CSV >*****************************************************************************************
btn-export = Exportar CSV
btn-import = Importar CSV
btn-preview = Previsualizar
btn-other-file = Otro archivo

title-import = Importar CSV: { $catalog }
field-import-file = Archivo CSV
help-import-file = Obligatorio. Una fila de cabecera y una fila por registro, separadas por comas o por puntos y comas, en UTF-8. Columnas: { $columns }. Obligatorias: { $required }; una columna que falte conserva los valores actuales. Columnas que identifican cada registro: { $keys }; los registros nuevos se dan de alta y los existentes se modifican. { $limits } Exporte el catálogo desde su listado para obtener un archivo con las columnas correctas.
help-import-limits = Como mucho { $rows } filas y { $size } por archivo.
help-import-limits-rows = Como mucho { $rows } filas por archivo.

col-record = Registro
col-line = Línea
col-result = Resultado
import-create = Se dará de alta.
import-update = Cambiará: { $columns }.
import-unchanged = Sin cambios.
import-summary = { $created } para dar de alta, { $updated } para modificar, { $unchanged } sin cambios y { $invalid } con errores.{ $invalid ->
    [0] {""}
   *[other] {" "}Corrija el archivo y vuelva a subirlo: no se importa nada mientras alguna fila tenga errores.
}
done-imported = Importación terminada: { $created } altas y { $updated } modificaciones.

import-error-encoding = El archivo no está en UTF-8. Vuelva a guardarlo como «CSV UTF-8».
import-error-empty = El archivo está vacío.
import-error-quotes = El archivo tiene unas comillas sin cerrar, desde la línea { $line }.
import-error-too-many = El archivo tiene demasiadas filas: se pueden importar como mucho { $max } de una vez.
import-error-too-large = El archivo es demasiado grande: se pueden importar como mucho { $max } de una vez.
import-error-unknown-column = Columna desconocida «{ $column }».
import-error-repeated-column = La columna «{ $column }» está repetida.
import-error-missing-column = Falta la columna «{ $column }».
import-error-repeated = El código está repetido en la línea { $line }.
import-error-changed = Los datos han cambiado desde la previsualización. Revise lo que se hará ahora antes de continuar.
import-error-line = Línea { $line }: { $error }

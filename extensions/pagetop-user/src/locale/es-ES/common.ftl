## pagetop-user — Español

# **< Metadatos de la extensión >**

extension_name        = PageTop Usuario
extension_description = Identidad de usuario, autenticación, roles y permisos para PageTop.

# **< Títulos de página >**

title-login                = Iniciar sesión
title-switch-user          = Cambiar de usuario
title-register             = Crear cuenta
title-password-reset       = Recuperar contraseña
title-new-password         = Establecer nueva contraseña
title-verify-email         = Confirmar tu correo
title-confirm-email-change = Confirmar tu nuevo correo
title-profile              = Mi perfil
title-profile-edit         = Editar mi perfil
title-profile-password     = Cambiar mi contraseña
title-profile-email        = Cambiar mi email
title-profile-signing-new  = Crear mi clave de firma
title-profile-signing      = Cambiar mi clave de firma

# **< Etiquetas de campos >**

field-username         = Usuario o email
field-password         = Contraseña
field-email            = Dirección de email
field-new-email        = Nueva dirección de email
field-confirm-password = Confirmar contraseña
field-new-password     = Nueva contraseña
field-current-password = Contraseña actual
field-remember-me      = Recuérdame

field-signing-code         = Clave de firma
field-signing-new-code     = Nueva clave de firma
field-signing-confirm-code = Repite la clave de firma

# **< Botones y enlaces >**

btn-login                = Entrar
btn-logout               = Cerrar sesión
btn-register             = Crear cuenta
btn-send-reset-link      = Enviar enlace
btn-set-password         = Cambiar contraseña
btn-verify-email         = Confirmar mi correo
btn-edit-profile         = Editar perfil
btn-change-email         = Cambiar email
btn-confirm-email-change = Confirmar la nueva dirección
btn-create-signing-code  = Crear clave de firma
btn-change-signing-code  = Cambiar clave de firma
btn-save-signing-code    = Guardar clave de firma
btn-sign-and-save        = Firmar y guardar
btn-sign-other           = No soy { $name }
btn-sign-cancel          = Soy { $name }
btn-enter                = Entrar

link-register        = Crear una cuenta
link-forgot-password = ¿Olvidaste tu contraseña?
link-back-to-login   = Volver al inicio de sesión

# **< Menú de cuenta >**

menu-account     = Cuenta
menu-admin       = Administración
menu-login       = Iniciar sesión
menu-profile     = Perfil
menu-switch-user = Cambiar de usuario

# **< Mensajes >**

msg-password-reset-sent =
    Si existe una cuenta con ese email, hemos enviado un enlace de recuperación.
    Revisa tu bandeja de entrada.

msg-verify-email = Pulsa el botón para confirmar tu dirección de correo y activar tu cuenta.

msg-verification-sent =
    Te hemos enviado un correo para confirmar tu dirección.
    Abre el enlace que contiene y confirma tu dirección para activar tu cuenta.

msg-email-change-sent =
    Te hemos enviado un enlace a la nueva dirección. Ábrelo y confírmala para aplicar el cambio;
    hasta entonces, tu cuenta conserva la dirección actual.

msg-email-change-pending =
    Tienes pendiente de confirmar el cambio a { $email }. Si pides otro, el enlace anterior dejará
    de valer.

msg-confirm-email-change = Pulsa el botón para usar esta dirección de correo en tu cuenta.

msg-login-required = Inicia sesión para continuar. Lo que acabas de enviar no se ha guardado.
msg-switch-user = Has iniciado sesión como { $name }. Al entrar con otra cuenta, se cerrará esta sesión.
msg-account-created = Tu cuenta se ha creado. Ya puedes iniciar sesión.
msg-email-verified = Tu dirección de correo se ha confirmado.
msg-password-reset-done = Tu contraseña se ha cambiado. Inicia sesión con la nueva.
msg-email-changed = Tu dirección de correo se ha cambiado.
msg-signing-code-saved = Tu clave de firma se ha guardado.
msg-signing-code-failures =
    { $n ->
        [one] Ha habido un intento fallido con tu clave de firma desde la última vez que la usaste. Si no has sido tú, cámbiala desde tu perfil.
       *[other] Ha habido { $n } intentos fallidos con tu clave de firma desde la última vez que la usaste. Si no has sido tú, cámbiala desde tu perfil.
    }
msg-signing-code-disabled = Tu clave de firma se ha desactivado tras demasiados intentos fallidos. Si no han sido tuyos, alguien la ha probado en una sesión tuya abierta. Elige una nueva desde tu perfil o la próxima vez que firmes.

# **< Correos >**

mail-greeting = Hola, { $username }:
mail-greeting-plain = Hola:
mail-link-expires =
    { $hours ->
        [one] El enlace caduca en una hora.
       *[other] El enlace caduca en { $hours } horas.
    }

mail-reset-subject = Recupera tu contraseña de { $app }
mail-reset-intro   = Hemos recibido una solicitud para restablecer la contraseña de tu cuenta. Para elegir una nueva, abre este enlace:
mail-reset-action  = Elegir una nueva contraseña
mail-reset-ignore  = Si no lo has solicitado tú, ignora este correo: tu contraseña no cambiará.

mail-verify-subject = Confirma tu correo en { $app }
mail-verify-intro   = Gracias por registrarte. Para activar tu cuenta, confirma tu dirección de correo abriendo este enlace:
mail-verify-action  = Confirmar mi correo
mail-verify-ignore  = Si no has creado ninguna cuenta, ignora este correo.

mail-email-change-subject = Confirma tu nuevo correo en { $app }
mail-email-change-intro   = Se ha pedido usar esta dirección de correo en una cuenta. Para confirmarla, abre este enlace:
mail-email-change-action  = Confirmar la nueva dirección
mail-email-change-ignore  = Si no lo has pedido tú, ignora este correo: la cuenta conservará su dirección actual.

mail-password-changed-subject     = Se ha cambiado tu contraseña de { $app }
mail-password-changed-intro       = Se acaba de cambiar la contraseña de tu cuenta. Si no has sido tú, restablécela cuanto antes desde este enlace:
mail-password-changed-admin-intro = Un administrador acaba de cambiar la contraseña de tu cuenta. Si no lo esperabas, restablécela desde este enlace:

mail-email-change-requested-subject = Se ha pedido cambiar tu correo de { $app }
mail-email-change-requested-intro   = Se ha pedido cambiar la dirección de correo de tu cuenta por otra. El cambio se aplicará cuando se confirme desde la nueva dirección. Si no has sido tú, restablece tu contraseña cuanto antes: así se cancela el cambio y se cierran todas las sesiones de tu cuenta.

mail-signing-code-saved-subject        = Nueva clave de firma en { $app }
mail-signing-code-saved-intro          = Se acaba de guardar una clave de firma nueva para tu cuenta, algo que sólo se puede hacer con tu contraseña. Si no has sido tú, alguien la conoce: restablécela cuanto antes desde este enlace y cambia después la clave de firma desde tu perfil, porque la que se ha guardado sigue valiendo hasta entonces.
mail-signing-code-saved-external-intro = Se acaba de guardar una clave de firma nueva para tu cuenta, algo que sólo se puede hacer con tu contraseña. Si no has sido tú, alguien la conoce: cámbiala cuanto antes en { $provider }, que es donde se gestiona, y cambia después la clave de firma desde tu perfil, porque la que se ha guardado sigue valiendo hasta entonces.

mail-notice-action = Restablecer mi contraseña
mail-notice-ignore = Si ya lo sabías, no tienes que hacer nada.

mail-reset-external-subject = Tu contraseña de { $app }
mail-reset-external-intro   = Hemos recibido una solicitud para restablecer la contraseña de tu cuenta, pero su contraseña no se gestiona en esta aplicación, sino en { $provider }. Cámbiala allí.
mail-reset-external-action  = Cómo cambiar mi contraseña

mail-preview-reset                       = Recuperación de contraseña
mail-preview-verify                      = Verificación del correo al registrarse
mail-preview-email-change                = Confirmación de una nueva dirección
mail-preview-email-change-requested      = Aviso de cambio de dirección pedido
mail-preview-password-changed            = Aviso de cambio de contraseña
mail-preview-password-changed-admin      = Aviso de cambio de contraseña por un administrador
mail-preview-reset-external              = Aviso de contraseña gestionada fuera
mail-preview-signing-code-saved          = Aviso de clave de firma nueva
mail-preview-signing-code-saved-external = Aviso de clave de firma nueva, con la contraseña gestionada fuera

# **< Mensajes de error >**

error-invalid-credentials       = Usuario o contraseña incorrectos.
error-account-blocked           = Tu cuenta está bloqueada. Contacta con el administrador.
error-account-pending           = Verifica tu dirección de email antes de iniciar sesión.
error-account-locked            = Demasiados intentos fallidos. Inténtalo de nuevo más tarde.
error-password-mismatch         = Las contraseñas no coinciden.
error-password-too-short        = La contraseña debe tener al menos { $n } caracteres.
error-invalid-timezone          = Zona horaria no válida.
error-invalid-language          = Idioma no válido.
error-invalid-theme             = Tema no válido.
error-about-too-long            = El texto «Sobre mí» no puede superar { $n } caracteres.
error-display-name-too-long     = El nombre visible no puede superar { $n } caracteres.
error-username-taken            = Este nombre de usuario ya está en uso o se confunde con otro existente.
error-invalid-username          = El nombre de usuario no es válido: revisa las reglas indicadas bajo el campo.
error-invalid-email             = La dirección de correo no es válida.
error-email-taken               = Esta dirección de email ya está registrada.
error-same-email                = La nueva dirección es la misma que la actual.
error-too-many-requests         = Demasiadas solicitudes. Inténtalo de nuevo más tarde.
error-token-invalid             = Este enlace no es válido o ha caducado.
error-current-password          = La contraseña actual no es correcta.
error-internal                  = Se ha producido un error inesperado. Inténtalo de nuevo.
error-account-awaiting-approval = Tu cuenta está pendiente de que un administrador la apruebe.
error-external-unavailable      = No se puede comprobar tu contraseña en este momento. Inténtalo de nuevo más tarde.
error-login-disallowed          = Tu cuenta no tiene acceso a esta aplicación.
error-login-not-registered      = No tienes una cuenta en esta aplicación. Pide que te den de alta.
error-login-conflict            = No se puede iniciar sesión con esta cuenta. Contacta con el administrador.
error-password-expired          = Tu contraseña ha caducado. Cámbiala antes de iniciar sesión.
error-password-managed          = La contraseña de esta cuenta no se gestiona en esta aplicación.
error-signing-code-invalid      = La clave de firma debe tener de { $min } a { $max } letras (A-Z) o cifras (0-9).
error-signing-code-mismatch     = Las claves de firma no coinciden.
error-signing-code-wrong        =
    { $n ->
        [one] La clave de firma no es correcta. Te queda un intento.
       *[other] La clave de firma no es correcta. Te quedan { $n } intentos.
    }
error-signing-password          = La contraseña no es correcta.
error-signing-not-allowed       = { $name } no puede hacer esta operación: no se ha guardado nada.
error-signing-enter-not-allowed = { $name } no puede entrar aquí.

# **< Firma de operaciones >**

signing-as         = Firma: { $name }
signing-as-meaning = Firma: { $name }, { $meaning }
signing-other      = Firma de otra persona

signing-enter-as         = Entrar como { $name }
signing-enter-as-meaning = Entrar como { $name }, { $meaning }
signing-enter-other      = Entrar como otra persona

signing-help-new         = Aún no tienes clave de firma. Escribe tu contraseña y elige una, de { $min } a { $max } letras (A-Z) o cifras (0-9): la próxima vez bastará con ella.
signing-help-disabled    = Tu clave de firma se ha desactivado tras demasiados intentos fallidos. Escribe tu contraseña y elige una nueva, de { $min } a { $max } letras (A-Z) o cifras (0-9).
signing-help-other       = Escribe tu usuario y tu contraseña para firmar. Al guardar, se cerrará la sesión de { $name } y se abrirá la tuya.
signing-help-enter-other = Escribe tu usuario y tu contraseña. Se cerrará la sesión de { $name } y se abrirá la tuya.
signing-help-password    = Aquí se pide tu contraseña, no tu clave de firma.

help-signing-code = De { $min } a { $max } letras (A-Z) o cifras (0-9), sin distinguir mayúsculas. Se pide en lugar de la contraseña al firmar operaciones.

# **< Estados de cuenta >**

status-active            = Activo
status-blocked           = Bloqueado
status-pending           = Pendiente de verificación de email
status-awaiting-approval = Pendiente de aprobación

# **< Roles de sistema >**

role-anonymous     = Anónimo
role-authenticated = Autenticado

# **< Administración: títulos de página >**

title-admin-users            = Usuarios
title-admin-user-new         = Nuevo usuario
title-admin-user-edit        = Editar usuario
title-admin-user-view        = Ver usuario
title-admin-user-password    = Restablecer contraseña
title-admin-user-history     = Historial de { $name }
title-admin-roles            = Roles
title-admin-role-new         = Nuevo rol
title-admin-role-edit        = Editar rol
title-admin-role-view        = Ver rol
title-admin-role-permissions = Permisos del rol
title-admin-role-history     = Historial de { $name }
title-admin-bundles          = Bloques de permisos
title-admin-bundle-new       = Nuevo bloque de permisos
title-admin-bundle-edit      = Editar bloque de permisos
title-admin-bundle-view      = Ver bloque de permisos
title-admin-bundle-history   = Historial de { $name }
title-admin-permissions      = Permisos
title-user-details           = Datos del usuario
title-role-details           = Datos del rol
title-bundle-details         = Datos del bloque

# **< Administración: descripciones de página >**

description-admin-users       = Gestiona las cuentas de usuario y su acceso.
description-admin-roles       = Gestiona los roles y sus permisos.
description-admin-bundles     = Agrupa permisos para incluirlos en varios roles a la vez.
description-admin-permissions = Consulta el catálogo de permisos por extensión.

# **< Administración: columnas de tabla >**

col-username          = Usuario
col-email             = Email
col-display-name      = Nombre visible
col-roles             = Roles
col-status            = Estado
col-actions           = Acciones
col-machine-name      = Nombre técnico
col-label             = Etiqueta
col-type              = Tipo
col-users-count       = Usuarios
col-permissions-count = Permisos
col-roles-count       = Roles
col-permission        = Permiso
col-origin            = Origen

# **< Administración: etiquetas de campos >**

field-username-admin        = Usuario
field-display-name          = Nombre visible
field-about                 = Sobre mí
field-member-since          = Miembro desde
field-language              = Idioma
field-timezone              = Zona horaria
field-theme                 = Tema
value-theme-site-default    = Tema del sitio: { $theme }
field-table-density         = Vista de las tablas
value-density-normal        = Normal
value-density-comfortable   = Cómoda
value-density-compact       = Compacta
field-origin                = Origen
value-origin-local          = Cuenta local
value-origin-pending        = Cuenta local, puede vincularse con { $provider }
value-role-managed          = { $role } (gestionado por { $provider })
field-machine-name          = Nombre técnico
field-label                 = Etiqueta
field-description           = Descripción
field-display-order         = Orden
field-roles                 = Roles
field-permissions           = Permisos
field-bundles               = Bloques de permisos
field-included-in           = Incluido en
value-permission-own        = Propio
value-permission-in-bundles = { $permission } - también en: { $bundles }
field-email-verified        = Email verificado
field-is-admin              = Administrador (acceso total)
field-search-users          = Buscar por usuario, email o nombre...

help-username-strict =
    Entre { $min } y { $max } caracteres: letras sin tildes ni eñes, números, punto, guion o guion
    bajo, empezando por una letra o un número. No se distinguen mayúsculas al iniciar sesión.

help-username-unicode =
    Entre { $min } y { $max } caracteres: letras de cualquier alfabeto (sin mezclarlos), números,
    punto, guion o guion bajo, empezando por una letra o un número. No se distinguen mayúsculas
    al iniciar sesión.

help-username-permissive =
    Entre { $min } y { $max } caracteres: letras de cualquier alfabeto (sin mezclarlos), números,
    espacios simples, punto, guion, guion bajo, apóstrofo o «+», empezando por una letra o un
    número. No se distinguen mayúsculas al iniciar sesión.

help-password-min-length = Al menos { $n } caracteres.

help-email-readonly = Para cambiarla, usa «Cambiar email» en tu perfil.

help-managed-by       = Gestionado por { $provider }.
help-account-managed  = Tu cuenta se gestiona en { $provider }: la contraseña y los datos que vienen de allí se cambian allí.
help-password-managed = La contraseña de esta cuenta se gestiona en { $provider } y no se puede cambiar desde aquí.
help-external-user    = La cuenta no tendrá contraseña en esta aplicación: se vinculará con { $provider } la primera vez que la persona inicie sesión con este nombre de usuario.

help-remember-me = Mantiene la sesión abierta usando una cookie. No marcar en un equipo compartido.

help-machine-name-immutable =
    Sólo minúsculas, dígitos y guiones bajos. No se puede cambiar tras crearlo.

help-admin-roles =
    Esta cuenta es de administrador y tiene todos los permisos. Estos roles se aplicarán si deja de
    serlo.

help-role-bundles =
    Los permisos de cada bloque se suman a los propios del rol, y un cambio en el bloque llega a
    todos los roles que lo incluyen.

bundle-reach-none = Este bloque no está incluido en ningún rol.
bundle-reach =
    Incluido en { $roles ->
        [one] un rol
       *[other] { $roles } roles
    }, con { $users ->
        [one] un usuario
       *[other] { $users } usuarios
    }. Los cambios en sus permisos les llegan al guardar.
bundle-reach-all =
    Incluido en { $roles ->
        [one] el rol «Autenticado»
       *[other] { $roles } roles, entre ellos «Autenticado»
    }: llega a todas las cuentas. Los cambios en sus permisos les llegan al guardar.
bundle-reach-anonymous =
    También llega a quien no ha iniciado sesión, porque lo incluye «Anónimo».

# **< Administración: botones y enlaces >**

btn-create-user          = Nuevo usuario
btn-create-role          = Nuevo rol
btn-create-bundle        = Nuevo bloque
btn-manage-permissions   = Gestionar permisos
btn-reset-password       = Restablecer contraseña
btn-block                = Bloquear
btn-activate             = Activar
btn-create-external-user = Nueva cuenta de { $provider }
btn-approve              = Aprobar
btn-allow-linking        = Permitir vincular con { $provider }
btn-cancel-linking       = No vincular con { $provider }
btn-grant-admin          = Conceder administrador
btn-revoke-admin         = Revocar administrador
btn-history              = Historial

# **< Administración: confirmaciones y distintivos >**

confirm-delete-role        = ¿Eliminar el rol «{ $name }»? Esta acción no se puede deshacer.
confirm-delete-bundle      = ¿Eliminar el bloque «{ $name }»? Esta acción no se puede deshacer.
confirm-block-title        = Bloquear la cuenta
confirm-block-account      = ¿Bloquear la cuenta «{ $name }»? Se cerrarán sus sesiones y no podrá iniciar sesión hasta que se active de nuevo.
confirm-grant-admin-title  = Conceder acceso total
confirm-grant-admin        = ¿Conceder acceso total a la cuenta «{ $name }»? Podrá hacerlo todo, sin depender de sus roles.
confirm-revoke-admin-title = Revocar acceso total
confirm-revoke-admin       = ¿Revocar el acceso total de la cuenta «{ $name }»? Sólo podrá hacer lo que permitan sus roles.
badge-system-role          = Sistema
badge-admin                = Administrador
badge-no-permissions       = Sin permisos
empty-users-list           = No se han encontrado usuarios.
empty-roles-list           = No se han encontrado roles.
empty-role-permissions     = Este rol no tiene permisos.
empty-bundles-list         = No se han encontrado bloques de permisos.
empty-bundle-permissions   = Este bloque no tiene permisos.

# **< Administración: mensajes de error >**

error-role-not-found               = Rol no encontrado.
error-role-machine-name-taken      = Este nombre técnico ya está en uso.
error-invalid-machine-name         = El nombre técnico sólo admite minúsculas, dígitos y guiones bajos, hasta { $n } caracteres.
error-invalid-role-label           = La etiqueta no puede quedar vacía ni superar { $n } caracteres.
error-role-locked                  = Este rol es de sistema y no se puede modificar.
error-role-in-use                  = Este rol tiene usuarios asignados y no se puede eliminar.
error-bundle-not-found             = Bloque de permisos no encontrado.
error-bundle-machine-name-taken    = Este nombre técnico ya está en uso.
error-invalid-bundle-label         = La etiqueta no puede quedar vacía ni superar { $n } caracteres.
error-bundle-in-use                = Este bloque está incluido en algún rol y no se puede eliminar.
error-last-administrator           = No se puede quitar al último administrador.
error-cannot-block-self            = No puedes bloquear tu propia cuenta.
error-cannot-modify-own-admin-flag = No puedes conceder ni revocar tu propio acceso total.
error-user-not-found               = Usuario no encontrado.
error-unknown-permission           = Clave de permiso desconocida.
error-identity-taken               = Otra cuenta ya está vinculada a esa identidad.
error-protected-account            = Una cuenta de administrador no puede estar vinculada a un proveedor de autenticación.
error-administrator-account        = Sólo un administrador puede gestionar la cuenta de un administrador.
error-not-pending-identity         = La cuenta no está a la espera de vincularse.

## pagetop-user — English (default)

# **< Extension metadata >**

extension_name        = PageTop User
extension_description = User identity, authentication, roles and permissions for PageTop.

# **< Page titles >**

title-login                = Sign in
title-switch-user          = Switch user
title-register             = Create account
title-password-reset       = Reset password
title-new-password         = Set new password
title-verify-email         = Confirm your email
title-confirm-email-change = Confirm your new email
title-profile              = My profile
title-profile-edit         = Edit my profile
title-profile-password     = Change my password
title-profile-email        = Change my email
title-profile-signing-new  = Create my signing code
title-profile-signing      = Change my signing code

# **< Field labels >**

field-username         = Username or email
field-password         = Password
field-email            = Email address
field-new-email        = New email address
field-confirm-password = Confirm password
field-new-password     = New password
field-current-password = Current password
field-remember-me      = Remember me

field-signing-code         = Signing code
field-signing-new-code     = New signing code
field-signing-confirm-code = Repeat the signing code

# **< Buttons and links >**

btn-login                = Sign in
btn-logout               = Sign out
btn-register             = Create account
btn-send-reset-link      = Send reset link
btn-set-password         = Change password
btn-verify-email         = Confirm my email
btn-edit-profile         = Edit profile
btn-change-email         = Change email
btn-confirm-email-change = Confirm the new address
btn-create-signing-code  = Create signing code
btn-change-signing-code  = Change signing code
btn-save-signing-code    = Save signing code
btn-sign-and-save        = Sign and save
btn-sign-other           = I am not { $name }
btn-sign-cancel          = I am { $name }
btn-enter                = Enter

link-register        = Create an account
link-forgot-password = Forgot your password?
link-back-to-login   = Back to sign in

# **< Account menu >**

menu-account     = Account
menu-admin       = Administration
menu-login       = Sign in
menu-profile     = Profile
menu-switch-user = Switch user

# **< Messages >**

msg-password-reset-sent =
    If an account with that email exists, we have sent a reset link.
    Please check your inbox.

msg-verify-email = Press the button to confirm your email address and activate your account.

msg-verification-sent =
    We have sent you an email to confirm your address.
    Open the link it contains and confirm your address to activate your account.

msg-email-change-sent =
    We have sent a link to the new address. Open it and confirm the address to apply the change;
    until then, your account keeps its current address.

msg-email-change-pending =
    The change to { $email } is pending confirmation. If you request another one, the previous link
    will no longer work.

msg-confirm-email-change = Press the button to use this email address in your account.

msg-login-required = Sign in to continue. What you just sent has not been saved.
msg-switch-user = You are signed in as { $name }. Signing in with another account will close this session.
msg-account-created = Your account has been created. You can now sign in.
msg-email-verified = Your email address has been confirmed.
msg-password-reset-done = Your password has been changed. Sign in with the new one.
msg-email-changed = Your email address has been changed.
msg-signing-code-saved = Your signing code has been saved.
msg-signing-code-failures =
    { $n ->
        [one] There has been one failed attempt with your signing code since you last used it. If it was not you, change it from your profile.
       *[other] There have been { $n } failed attempts with your signing code since you last used it. If it was not you, change it from your profile.
    }
msg-signing-code-disabled = Your signing code has been disabled after too many failed attempts. If they were not yours, someone tried it in an open session of yours. Choose a new one from your profile or the next time you sign an operation.

# **< Emails >**

mail-greeting = Hello { $username },
mail-greeting-plain = Hello,
mail-link-expires =
    { $hours ->
        [one] The link expires in one hour.
       *[other] The link expires in { $hours } hours.
    }

mail-reset-subject = Reset your { $app } password
mail-reset-intro   = We received a request to reset the password of your account. To choose a new one, open this link:
mail-reset-action  = Choose a new password
mail-reset-ignore  = If you did not request it, ignore this email: your password will not change.

mail-verify-subject = Confirm your email for { $app }
mail-verify-intro   = Thank you for signing up. To activate your account, confirm your email address by opening this link:
mail-verify-action  = Confirm my email
mail-verify-ignore  = If you did not create an account, ignore this email.

mail-email-change-subject = Confirm your new email for { $app }
mail-email-change-intro   = Someone asked to use this email address in an account. To confirm it, open this link:
mail-email-change-action  = Confirm the new address
mail-email-change-ignore  = If you did not request it, ignore this email: the account will keep its current address.

mail-password-changed-subject     = Your { $app } password has changed
mail-password-changed-intro       = The password of your account has just been changed. If it was not you, reset it as soon as possible from this link:
mail-password-changed-admin-intro = An administrator has just changed the password of your account. If you did not expect it, reset it from this link:

mail-email-change-requested-subject = A change of your { $app } email was requested
mail-email-change-requested-intro   = Someone asked to change the email address of your account to another one. The change will apply once it is confirmed from the new address. If it was not you, reset your password as soon as possible: this cancels the change and signs out every session of your account.

mail-signing-code-saved-subject        = New signing code for { $app }
mail-signing-code-saved-intro          = A new signing code has just been saved for your account, which can only be done with your password. If it was not you, someone knows it: reset it as soon as possible from this link, then change the signing code from your profile, because the one just saved stays valid until then.
mail-signing-code-saved-external-intro = A new signing code has just been saved for your account, which can only be done with your password. If it was not you, someone knows it: change it as soon as possible in { $provider }, which manages it, then change the signing code from your profile, because the one just saved stays valid until then.

mail-notice-action = Reset my password
mail-notice-ignore = If you already knew, you do not need to do anything.

mail-reset-external-subject = Your { $app } password
mail-reset-external-intro   = We have received a request to reset the password of your account, but its password is not managed by this application: it is managed by { $provider }. Please change it there.
mail-reset-external-action  = How to change my password

mail-preview-reset                       = Password reset
mail-preview-verify                      = Email verification on sign-up
mail-preview-email-change                = Confirmation of a new address
mail-preview-email-change-requested      = Notice of a requested address change
mail-preview-password-changed            = Notice of a password change
mail-preview-password-changed-admin      = Notice of a password change by an administrator
mail-preview-reset-external              = Notice of a password managed elsewhere
mail-preview-signing-code-saved          = Notice of a new signing code
mail-preview-signing-code-saved-external = Notice of a new signing code, with the password managed elsewhere

# **< Error messages >**

error-invalid-credentials       = Invalid username or password.
error-account-blocked           = Your account is blocked. Please contact the administrator.
error-account-pending           = Please verify your email address before signing in.
error-account-locked            = Too many failed attempts. Please try again later.
error-password-mismatch         = Passwords do not match.
error-password-too-short        = Password must be at least { $n } characters.
error-invalid-timezone          = Invalid timezone.
error-invalid-language          = Invalid language.
error-invalid-theme             = Invalid theme.
error-about-too-long            = The "About me" text must be at most { $n } characters.
error-display-name-too-long     = The display name must be at most { $n } characters.
error-username-taken            = This username is already taken or can be mistaken for an existing one.
error-invalid-username          = The username is not valid: check the rules shown below the field.
error-invalid-email             = The email address is not valid.
error-email-taken               = This email address is already registered.
error-same-email                = The new address is the same as the current one.
error-too-many-requests         = Too many requests. Please try again later.
error-token-invalid             = This link is invalid or has expired.
error-current-password          = The current password is incorrect.
error-internal                  = An unexpected error occurred. Please try again.
error-account-awaiting-approval = Your account is waiting for an administrator to approve it.
error-external-unavailable      = Your password cannot be checked right now. Please try again later.
error-login-disallowed          = Your account has no access to this application.
error-login-not-registered      = You have no account in this application. Ask to be registered.
error-login-conflict            = You cannot sign in with this account. Please contact the administrator.
error-password-expired          = Your password has expired. Change it before signing in.
error-password-managed          = The password of this account is not managed by this application.
error-signing-code-invalid      = The signing code must have from { $min } to { $max } letters (A-Z) or digits (0-9).
error-signing-code-mismatch     = The signing codes do not match.
error-signing-code-wrong        =
    { $n ->
        [one] The signing code is incorrect. You have one attempt left.
       *[other] The signing code is incorrect. You have { $n } attempts left.
    }
error-signing-password          = The password is incorrect.
error-signing-not-allowed       = { $name } cannot do this operation: nothing has been saved.
error-signing-enter-not-allowed = { $name } cannot enter here.

# **< Signing operations >**

signing-as         = Signature: { $name }
signing-as-meaning = Signature: { $name }, { $meaning }
signing-other      = Signature of another person

signing-enter-as         = Enter as { $name }
signing-enter-as-meaning = Enter as { $name }, { $meaning }
signing-enter-other      = Enter as another person

signing-help-new         = You have no signing code yet. Enter your password and choose one, from { $min } to { $max } letters (A-Z) or digits (0-9): next time it will be all you need.
signing-help-disabled    = Your signing code has been disabled after too many failed attempts. Enter your password and choose a new one, from { $min } to { $max } letters (A-Z) or digits (0-9).
signing-help-other       = Enter your username and password to sign. On saving, the session of { $name } will be closed and yours will be opened.
signing-help-enter-other = Enter your username and password. The session of { $name } will be closed and yours will be opened.
signing-help-password    = Your password is asked here, not your signing code.

help-signing-code = From { $min } to { $max } letters (A-Z) or digits (0-9), case insensitive. It is asked instead of the password when signing operations.

# **< Account statuses >**

status-active            = Active
status-blocked           = Blocked
status-pending           = Pending email verification
status-awaiting-approval = Awaiting approval

# **< System roles >**

role-anonymous     = Anonymous
role-authenticated = Authenticated

# **< Admin: page titles >**

title-admin-users            = Users
title-admin-user-new         = New user
title-admin-user-edit        = Edit user
title-admin-user-view        = View user
title-admin-user-password    = Reset password
title-admin-user-history     = History of { $name }
title-admin-roles            = Roles
title-admin-role-new         = New role
title-admin-role-edit        = Edit role
title-admin-role-view        = View role
title-admin-role-permissions = Role permissions
title-admin-role-history     = History of { $name }
title-admin-bundles          = Permission bundles
title-admin-bundle-new       = New permission bundle
title-admin-bundle-edit      = Edit permission bundle
title-admin-bundle-view      = View permission bundle
title-admin-bundle-history   = History of { $name }
title-admin-permissions      = Permissions
title-user-details           = User details
title-role-details           = Role details
title-bundle-details         = Bundle details

# **< Admin: page descriptions >**

description-admin-users       = Manage user accounts and access.
description-admin-roles       = Manage roles and their permissions.
description-admin-bundles     = Group permissions to include them in several roles at once.
description-admin-permissions = Browse the permission catalog by extension.

# **< Admin: table columns >**

col-username          = Username
col-email             = Email
col-display-name      = Display name
col-roles             = Roles
col-status            = Status
col-actions           = Actions
col-machine-name      = Machine name
col-label             = Label
col-type              = Type
col-users-count       = Users
col-permissions-count = Permissions
col-roles-count       = Roles
col-permission        = Permission
col-origin            = Origin

# **< Admin: field labels >**

field-username-admin        = Username
field-display-name          = Display name
field-about                 = About me
field-member-since          = Member since
field-language              = Language
field-timezone              = Timezone
field-theme                 = Theme
value-theme-site-default    = Site theme: { $theme }
field-table-density         = Table view
value-density-normal        = Normal
value-density-comfortable   = Comfortable
value-density-compact       = Compact
field-origin                = Origin
value-origin-local          = Local account
value-origin-pending        = Local account, may be linked with { $provider }
value-role-managed          = { $role } (managed by { $provider })
field-machine-name          = Machine name
field-label                 = Label
field-description           = Description
field-weight                = Weight
field-roles                 = Roles
field-permissions           = Permissions
field-bundles               = Permission bundles
field-included-in           = Included in
value-permission-own        = Own
value-permission-in-bundles = { $permission } - also in: { $bundles }
field-email-verified        = Email verified
field-is-admin              = Administrator (unrestricted access)
field-search-users          = Search by username, email or name...

help-username-strict =
    { $min } to { $max } characters: unaccented letters, digits, period, hyphen or underscore,
    starting with a letter or digit. Case is ignored when signing in.

help-username-unicode =
    { $min } to { $max } characters: letters of any alphabet (without mixing them), digits, period,
    hyphen or underscore, starting with a letter or digit. Case is ignored when signing in.

help-username-permissive =
    { $min } to { $max } characters: letters of any alphabet (without mixing them), digits, single
    spaces, period, hyphen, underscore, apostrophe or "+", starting with a letter or digit. Case is
    ignored when signing in.

help-password-min-length = At least { $n } characters.

help-email-readonly = To change it, use "Change email" in your profile.

help-managed-by       = Managed by { $provider }.
help-account-managed  = Your account is managed by { $provider }: change your password and the data that comes from there in { $provider }.
help-password-managed = The password of this account is managed by { $provider } and cannot be changed here.
help-external-user    = The account will have no password in this application: it will be linked with { $provider } the first time the person signs in with this username.

help-remember-me = Keeps you signed in using a cookie. Do not check on a shared device.

help-machine-name-immutable =
    Lowercase letters, digits and underscores only. Cannot be changed after creation.

help-admin-roles =
    This is an administrator account with every permission. These roles will apply if it stops
    being one.

help-role-bundles =
    The permissions of each bundle add to the role's own, and a change in the bundle reaches every
    role that includes it.

bundle-reach-none = This bundle is not included in any role.
bundle-reach =
    Included in { $roles ->
        [one] one role
       *[other] { $roles } roles
    }, with { $users ->
        [one] one user
       *[other] { $users } users
    }. Changes to its permissions reach them on saving.
bundle-reach-all =
    Included in { $roles ->
        [one] the "Authenticated" role
       *[other] { $roles } roles, among them "Authenticated"
    }: it reaches every account. Changes to its permissions reach them on saving.
bundle-reach-anonymous =
    It also reaches whoever has not signed in, because "Anonymous" includes it.

# **< Admin: buttons and links >**

btn-create-user          = New user
btn-create-role          = New role
btn-create-bundle        = New bundle
btn-manage-permissions   = Manage permissions
btn-reset-password       = Reset password
btn-block                = Block
btn-activate             = Activate
btn-create-external-user = New { $provider } account
btn-approve              = Approve
btn-allow-linking        = Allow linking with { $provider }
btn-cancel-linking       = Do not link with { $provider }
btn-grant-admin          = Grant administrator
btn-revoke-admin         = Revoke administrator
btn-history              = History

# **< Admin: confirmations and badges >**

confirm-delete-role        = Delete the role "{ $name }"? This cannot be undone.
confirm-delete-bundle      = Delete the bundle "{ $name }"? This cannot be undone.
confirm-block-title        = Block account
confirm-block-account      = Block the account "{ $name }"? Its sessions will be closed and it will not be able to sign in until it is activated again.
confirm-grant-admin-title  = Grant unrestricted access
confirm-grant-admin        = Grant unrestricted access to the account "{ $name }"? It will be able to do everything, regardless of its roles.
confirm-revoke-admin-title = Revoke unrestricted access
confirm-revoke-admin       = Revoke unrestricted access from the account "{ $name }"? It will only be able to do what its roles allow.
badge-system-role          = System
badge-admin                = Administrator
badge-no-permissions       = No permissions
empty-users-list           = No users found.
empty-roles-list           = No roles found.
empty-role-permissions     = This role has no permissions.
empty-bundles-list         = No permission bundles found.
empty-bundle-permissions   = This bundle has no permissions.

# **< Admin: error messages >**

error-role-not-found               = Role not found.
error-role-machine-name-taken      = This machine name is already taken.
error-invalid-machine-name         = Machine name may only contain lowercase letters, digits and underscores, up to { $n } characters.
error-invalid-role-label           = The label must not be blank or longer than { $n } characters.
error-role-locked                  = This role is a system role and cannot be modified.
error-role-in-use                  = This role has users assigned and cannot be deleted.
error-bundle-not-found             = Permission bundle not found.
error-bundle-machine-name-taken    = This machine name is already taken.
error-invalid-bundle-label         = The label must not be blank or longer than { $n } characters.
error-bundle-in-use                = This bundle is included in some role and cannot be deleted.
error-last-administrator           = Cannot remove the last administrator.
error-cannot-block-self            = You cannot block your own account.
error-cannot-modify-own-admin-flag = You cannot grant or revoke your own unrestricted access.
error-user-not-found               = User not found.
error-unknown-permission           = Unknown permission key.
error-identity-taken               = Another account is already linked to that identity.
error-protected-account            = An administrator account cannot be linked to an authentication provider.
error-administrator-account        = Only an administrator can manage an administrator account.
error-not-pending-identity         = The account is not waiting to be linked.

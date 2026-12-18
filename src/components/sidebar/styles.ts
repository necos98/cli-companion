// Classi condivise dai pulsanti e dai menu della sidebar.

export const ICON_BTN =
  "flex h-6 w-6 flex-shrink-0 items-center justify-center rounded-[5px] text-muted-foreground transition-colors hover:bg-surface-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring [&_svg]:size-[13px]";

/** Azioni che compaiono al passaggio del mouse (e restano raggiungibili da tastiera); la riga è `group/line`. */
export const HOVER_ACTION =
  "opacity-0 group-hover/line:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100";

export const MENU_ITEM =
  "rounded-md px-2.5 py-[7px] text-[13px] text-text-secondary focus:bg-surface-2 focus:text-foreground";

export const MENU_CONTENT = "w-[220px] rounded-[10px] border-border-strong bg-surface p-1";

/**
 * Voce aperta nell'albero (Home, In attesa di te, workspace, sessione): barra verticale di 2px a sinistra,
 * sfondo più chiaro del resto e grassetto. Chi la usa deve essere `relative`.
 */
export const SELECTED =
  "bg-sel font-semibold text-foreground before:absolute before:inset-y-0 before:left-0 before:w-0.5 before:rounded-[1px] before:bg-foreground";

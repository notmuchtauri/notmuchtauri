<script setup lang="ts">
import { ref, onMounted, onUnmounted, provide, computed, nextTick } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { Message, FolderNode, AppConfig, MessageDto, SearchResult, ThreadDto, Mailto, OutboxEntry, ReplyMode } from "./types";
import { DRAFTS_QUERY } from "./utils/drafts";
import ShortcutsHelp from "./components/ShortcutsHelp.vue";
import InboxSummary from "./components/InboxSummary.vue";
import MailingLists from "./components/MailingLists.vue";
import NaturalSearch from "./components/NaturalSearch.vue";
import OutboxView from "./components/OutboxView.vue";
import ContactsView from "./components/ContactsView.vue";
import DraftsCleanup from "./components/DraftsCleanup.vue";
import TrashEmpty from "./components/TrashEmpty.vue";
import { useKeyboardShortcuts } from "./composables/useKeyboardShortcuts";
import { useHoverPreview } from "./composables/useHoverPreview";
import { density, savedPane1, savedPane2, PANE_DEFAULTS, stepMailZoom, resetMailZoom } from "./composables/useUiPrefs";
import ThreadHoverPreview from "./components/ThreadHoverPreview.vue";
import { visibleTags } from "./utils/listTags";
import MailDetail from "./components/MailDetail.vue";
import FolderTree from "./components/FolderTree.vue";
import ComposeView from './components/ComposeView.vue';
import SettingsModal from './components/SettingsModal.vue'
import { listen, UnlistenFn } from "@tauri-apps/api/event"; 


const searchQuery = ref("");
// Recherche en langage naturel (✨) : la requête générée est montrée avant d'être lancée.
const naturalSearchOpen = ref(false);
function runNaturalSearch(query: string) {
  searchQuery.value = query;
  naturalSearchOpen.value = false;
  searchResetPage();
}
const messages = ref<Message[]>([]);
const selectedMessageId = ref<string | null>(null);
const isLoading = ref(false);
const error = ref<string | null>(null);
const currentPath = ref<string | null>(null);

// Configuration & Folder state
const rootPath = ref(['']);
const mailPath= ref('');
const folderTree = ref<FolderNode[]>([]);
const isScanning = ref(false);

  const currentPage = ref(1)
  const pageSize = ref( 100); // Fixed page size
const totalResults = ref(0);

// Computed property for total page count
const totalPages = computed(() => Math.ceil(totalResults.value / pageSize.value!));


// --- Logique de Redimensionnement (Splitters) ---
// Largeurs mémorisées entre deux sessions (enregistrées au relâchement du séparateur).
const pane1Width = ref(savedPane1.value);
const pane2Width = ref(savedPane2.value);

/** Double-clic sur un séparateur : largeur par défaut. */
function resetPane(pane: 'pane1' | 'pane2') {
  if (pane === 'pane1') { pane1Width.value = PANE_DEFAULTS.pane1; savedPane1.value = PANE_DEFAULTS.pane1; }
  else { pane2Width.value = PANE_DEFAULTS.pane2; savedPane2.value = PANE_DEFAULTS.pane2; }
}
const isDragging = ref<'pane1' | 'pane2' | null>(null);
const config = ref<AppConfig>();

function startDrag(pane: 'pane1' | 'pane2') {
  isDragging.value = pane;
  document.addEventListener("mousemove", onDrag);
  document.addEventListener("mouseup", stopDrag);

  // Amélioration UX : Change le curseur global et empêche la sélection de texte pendant le redimensionnement
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
}

function onDrag(e: MouseEvent) {
  if (isDragging.value === 'pane1') {
    // Largeur min 150px, max 500px pour le volet 1
    const newWidth = Math.max(150, Math.min(e.clientX, 500));
    pane1Width.value = newWidth;
  } else if (isDragging.value === 'pane2') {
    // La largeur du volet 2 dépend de la position de la souris moins la largeur du volet 1
    const newWidth = Math.max(200, Math.min(e.clientX - pane1Width.value, 800));
    pane2Width.value = newWidth;
  }
}

function stopDrag() {
  if (isDragging.value === 'pane1') savedPane1.value = pane1Width.value;
  if (isDragging.value === 'pane2') savedPane2.value = pane2Width.value;
  isDragging.value = null;
  document.removeEventListener("mousemove", onDrag);
  document.removeEventListener("mouseup", stopDrag);

  // Restaure le curseur normal
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
}

onUnmounted(() => {
  stopDrag(); // Nettoyage au cas où
});


const getConfig:()=> AppConfig|undefined = ()=> {
  return config.value;
}

provide('appConfig',getConfig);



function changePage(delta: number) {
  currentPage.value += delta;
  search( "newest-first", searchQuery.value, currentPage.value);
}


async function initApp() {
  try {
    // 1. Load configuration
    const config1 = await invoke<AppConfig>('get_config');
    config.value = config1;
    rootPath.value = [...config.value.maildir_stores!.map(acc => acc.path)];
    mailPath.value = config.value.root_mail_dir?config.value.root_mail_dir:'';

    pageSize.value = config1.limit

    // 2. Initial scan if root path exists
    if (rootPath.value) {
      await scanFolders(rootPath.value);
      currentPath.value = config.value.maildir_stores![0].inbox ;
      await search();

    }
  } catch (e) {
    error.value = "Impossible de charger la configuration de l'application.";
  }
}

// --- Non lus par dossier (arbre) : un seul appel notmuch pour tout l'arbre ---
const unreadCounts = ref<Record<string, number>>({});
let folderCountsTimer: ReturnType<typeof setTimeout> | null = null;

/** Recompte les non lus peu après une action (regroupe les rafales). */
function refreshFolderCounts(delay = 400) {
  if (folderCountsTimer) clearTimeout(folderCountsTimer);
  folderCountsTimer = setTimeout(loadFolderCounts, delay);
}

async function loadFolderCounts() {
  folderCountsTimer = null;
  const paths: string[] = [];
  const walk = (n: FolderNode) => { paths.push(n.path); n.children?.forEach(walk); };
  folderTree.value.forEach(walk);
  if (!paths.length) return;
  try {
    const counts = await invoke<(number | null)[]>('folder_unread_counts', {
      folders: paths.map(p => getRelativePath(p).replace(/\/+$/, '')),
    });
    const next: Record<string, number> = {};
    paths.forEach((p, i) => { const c = counts[i]; if (typeof c === 'number') next[p] = c; });
    unreadCounts.value = next;
  } catch {
    // Compteurs facultatifs : l'arbre reste utilisable sans eux.
  }
}

async function scanFolders(path: string[]) {
  isScanning.value = true;
  try {
    folderTree.value = await invoke<FolderNode[]>('scan_mail_folders', { notmuchroot: mailPath.value, rootpaths: [...path] });
    refreshFolderCounts(0);
  } catch (e) {
    error.value = "Impossible de parcourir les dossiers : " + e;
  } finally {
    isScanning.value = false;
  }
}

function getRelativePath(absolutePath: string) {
  if (!rootPath.value) return absolutePath;

  // Remove the root path from the absolute path
  let relative = absolutePath.replace(mailPath.value, "");

  // Remove leading slash if present
  if (relative.startsWith("/")) {
    relative = relative.substring(1);
  }

  return relative;
}

async function searchResetPage(sort: string = "newest-first", customQuery: string = "",page: number = 1) {
  currentPage.value=1
  search(sort,customQuery, page);

}

async function search(sort: string = "newest-first", customQuery: string = "",page: number = currentPage.value) {
  isLoading.value = true;
  error.value = null;
  const limit = config.value?.limit? config.value?.limit:1000;
  let finalQuery = customQuery || searchQuery.value || "";

  if (currentPath.value) {
    const relativePath = getRelativePath(currentPath.value);

    if (customQuery || searchQuery.value) {
      finalQuery = `path:"${relativePath}/**" ${finalQuery}`;
    } else {
      finalQuery = `path:"${relativePath}/**"`;
    }
  }

  try {
    const response = await invoke<SearchResult>("search_messages", {
      query: finalQuery,
      limit,
      sort,
      offset: (page - 1) * limit
    });



     messages.value = response.messages;
    refreshFolderCounts();
    totalResults.value = response.total;
        scrollToSelectedMessage();

  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    resetAutoSearchTimer();
    isLoading.value = false;
  }
}

function selectMessage(id: string) {

  selectedMessageId.value = null; // Reset to trigger re-render
  selectedMessageId.value = id;
  if (searchQuery.value === DRAFTS_QUERY) { openThreadDraft(id); return; }
  openThread(id);
}

// --- Brouillons ---
const draftCount = ref(0);
/** Brouillons ouverts dans un onglet de rédaction : le nettoyage n'y touche pas. */
const openDraftIds = computed(() => openTabs.value.flatMap(t => t.type === 'COMPOSE' && t.draftId ? [t.draftId] : []));
function onDraftsCleaned(count: number) {
  if (count) { refreshDraftCount(); search(); }
}
/** Nettoyage automatique (réglage) : au démarrage puis une fois par jour. */
let draftsCleanupTimer: ReturnType<typeof setInterval> | undefined;
async function autoCleanDrafts() {
  const days = config.value?.drafts_max_age_days;
  if (!days || days < 1) return;
  try {
    const n = await invoke<number>('drafts_trash_old', { days, keep: openDraftIds.value });
    if (n) console.info(`[brouillons] ${n} brouillon(s) de plus de ${days} jours mis à la corbeille`);
  } catch (e) {
    console.error('[brouillons] nettoyage automatique :', e);
  }
}
let unlistenDrafts: UnlistenFn | null = null;
let unlistenTrash: UnlistenFn | null = null;

// --- Corbeille (messages étiquetés deleted) ---
const TRASH_QUERY = 'tag:deleted';
const trashCount = ref(0);
async function refreshTrashCount() {
  try { trashCount.value = await invoke<number>('trash_count'); } catch { /* indicateur seulement */ }
}
function showTrash() {
  selectedListTag.value = null;
  currentPath.value = null;
  searchQuery.value = TRASH_QUERY;
  searchResetPage();
}
function onTrashEmptied() {
  refreshTrashCount();
  search();
}
async function refreshDraftCount() {
  try { draftCount.value = await invoke<number>('draft_count'); } catch { /* indicateur seulement */ }
}
function showDrafts() {
  selectedListTag.value = null;
  currentPath.value = null;
  searchQuery.value = DRAFTS_QUERY;
  searchResetPage();
}
/** Rouvre un brouillon dans un onglet de rédaction (ou l'onglet qui l'édite déjà). */
function openDraft(id: string, subject = '') {
  const existing = openTabs.value.find(t => t.type === 'COMPOSE' && t.draftId === id);
  if (existing) { activeTabId.value = existing.id; return; }
  const newId = crypto.randomUUID();
  openTabs.value.push({
    id: newId, type: 'COMPOSE', replyMode: 'draft', draftId: id,
    title: composeTitle('draft', subject), originalMessageId: '', isHtml: true, message: null,
  });
  activeTabId.value = newId;
}
provide('openDraft', openDraft);
/** Dans la liste des brouillons : le brouillon le plus récent du fil, en rédaction. */
async function openThreadDraft(threadId: string) {
  try {
    const threads = await invoke<ThreadDto[]>('get_message_details', { id: threadId, exclude: true });
    const all: MessageDto[] = [];
    const walk = (list: MessageDto[]) => list.forEach(m => { all.push(m); walk(m.replies); });
    threads.forEach(t => walk(t.roots));
    const draft = all.filter(m => m.tags.includes('draft') && !m.tags.includes('deleted'))
      .sort((a, b) => b.timestamp - a.timestamp)[0];
    if (draft) openDraft(draft.id, draft.subject);
    else openThread(threadId);
  } catch {
    openThread(threadId);
  }
}


// --- Listes de diffusion ---
const selectedListTag = ref<string | null>(null);
const listsRefreshKey = ref(0);

function onListSelected(tag: string) {
  selectedListTag.value = tag;
  currentPath.value = null;
  searchQuery.value = `tag:"${tag}"`;
  searchResetPage();
}

function onListChanged(tag: string) {
  if (selectedListTag.value === tag) search();
}

function openComposePrefilled(mailto: Mailto) {
  const newId = crypto.randomUUID();
  openTabs.value.push({
    id: newId,
    replyMode: 'new',
    type: 'COMPOSE',
    title: `Nouveau message`,
    originalMessageId: '',
    isHtml: true,
    message: null,
    prefill: mailto,
  });
  activeTabId.value = newId;
}

function onFolderSelected(path: string) {
  selectedListTag.value = null;
  searchQuery.value = "";
  currentPath.value = path;
  currentPage.value=1
  search();
}

let unlistenMailSync: UnlistenFn | null = null;
let unlistenOpenThread: UnlistenFn | null = null;
let unlistenOutbox: UnlistenFn | null = null;

// --- Boîte d'envoi ---
const outboxCount = ref(0);
const outboxStopped = ref(0);
async function refreshOutboxCount() {
  try {
    const entries = await invoke<OutboxEntry[]>('outbox_list');
    outboxCount.value = entries.length;
    outboxStopped.value = entries.filter(e => e.stopped).length;
  } catch { /* indicateur seulement */ }
}
function openContactsTab() {
  const existing = openTabs.value.find(t => t.type === 'CONTACTS');
  if (existing) { activeTabId.value = existing.id; return; }
  const id = crypto.randomUUID();
  openTabs.value.push({ id, type: 'CONTACTS', replyMode: 'none', title: "👥 Contacts", isHtml: true, message: null });
  activeTabId.value = id;
}
function openOutboxTab() {
  const existing = openTabs.value.find(t => t.type === 'OUTBOX');
  if (existing) { activeTabId.value = existing.id; return; }
  const id = crypto.randomUUID();
  openTabs.value.push({ id, type: 'OUTBOX', replyMode: 'none', title: "📤 Envoi en attente", isHtml: true, message: null });
  activeTabId.value = id;
}

onMounted(async () => {
  await initApp();
  document.addEventListener('click', closeContextMenu);

   // 2. Écoute l'événement émis par Rust
  refreshOutboxCount();
  unlistenOutbox = await listen("outbox-changed", refreshOutboxCount);
  refreshDraftCount();
  refreshTrashCount();
  unlistenTrash = await listen("trash-changed", refreshTrashCount);
  autoCleanDrafts();
  draftsCleanupTimer = setInterval(autoCleanDrafts, 24 * 3600 * 1000);
  unlistenDrafts = await listen("drafts-changed", () => {
    refreshDraftCount();
    if (searchQuery.value === DRAFTS_QUERY) search();
  });
  // Clic sur une notification de nouveau message : ouvrir le fil.
  unlistenOpenThread = await listen<string>("open-thread", (event) => {
    if (typeof event.payload === 'string' && event.payload) selectMessage(event.payload);
  });
  unlistenMailSync = await listen("mail-synced", (accountName) => {
    listsRefreshKey.value++;
    console.error("📨 Événement mail-synced reçu depuis Rust ! Lancement de la recherche...", accountName.payload,config.value?.maildir_stores);    
    config.value?.maildir_stores?.filter(acc => acc.accountname === accountName.payload).forEach(acc => {
      console.error(`📨 Synchronisation terminée pour le compte ${acc.name} : ${acc.accountname} (${acc.path})`);
      console.error(`📨 Dossier actuel : ${currentPath.value}`);
      if (currentPath.value && currentPath.value.startsWith(acc.path)) {
        console.error(`📨 Le dossier actuel ${currentPath.value} appartient au compte synchronisé. Relance de la recherche...`);
        search();
      }
    });    
  });
});



interface Tab {
  id: string;
  type: 'VIEW' | 'COMPOSE' | 'SUMMARY' | 'OUTBOX' | 'CONTACTS';
  replyMode: ReplyMode;
  title: string;
  /** Brouillon édité par l'onglet de rédaction (Message-ID de sa dernière version). */
  draftId?: string;
  threadId?: string; // For VIEW
  originalMessageId?: string; // For COMPOSE (to know who we are replying to)
  isHtml: boolean,
  message: MessageDto | null
  /** Texte placé en tête d'une réponse (ex. réponse rapide suggérée par l'IA). */
  initialText?: string
  /** Fils non lus figés à l'ouverture d'un onglet de résumé IA. */
  summaryThreads?: Message[]
  /** Nouveau message pré-rempli (ex. désinscription d'une liste). */
  prefill?: Mailto
  /** Onglet d'aperçu : réutilisé par le prochain clic simple dans la liste. */
  preview?: boolean
}

const openTabs = ref<Tab[]>([]);
const activeTabId = ref<string | null>(null);

/**
 * Ouvre un fil. `preview` (clic simple) : l'onglet d'aperçu est réutilisé.
 * Sinon (double-clic, Entrée) : onglet permanent ; un aperçu du même fil le devient.
 */
function openThread(id: string, preview = false) {
  const title = messages.value.find(m => m.id === id)?.subject?.trim() || 'Sans objet';
  const existing = openTabs.value.find(t => t.type === 'VIEW' && t.threadId === id);
  if (existing) {
    if (!preview) existing.preview = false;
    activeTabId.value = existing.id;
    return;
  }
  const previewTab = preview ? openTabs.value.find(t => t.type === 'VIEW' && t.preview) : undefined;
  if (previewTab) {
    threadsByTab.delete(previewTab.id);
    previewTab.threadId = id;
    previewTab.title = title;
    activeTabId.value = previewTab.id;
    return;
  }
  const newId = crypto.randomUUID();
  openTabs.value.push({
    id: newId,
    type: 'VIEW',
    replyMode: 'none',
    title,
    threadId: id,
    isHtml: true,
    message: null,
    preview,
  });
  activeTabId.value = newId;
}

/** Fil affiché dans l'onglet actif, mis en évidence dans la liste. */
const openThreadId = computed(() => {
  const tab = openTabs.value.find(t => t.id === activeTabId.value);
  return tab?.type === 'VIEW' ? tab.threadId ?? null : null;
});

/** Titre d'onglet de rédaction : préfixe du mode suivi du sujet. */
function composeTitle(mode: Tab['replyMode'], subject: string): string {
  const prefix = { reply: 'Re', 'reply-all': 'Re (tous)', forward: 'Tr', 'forward-attachment': 'Tr (PJ)', editasnew: 'Modifier', draft: '📝 Brouillon', new: '', none: '' }[mode];
  const clean = subject?.trim() || 'Sans objet';
  return prefix ? `${prefix} : ${clean}` : clean;
}

const openReply = (message: MessageDto, subject: string, replyMode: ReplyMode,
  initialText?: string
) => {
  const newId = crypto.randomUUID();

  openTabs.value.push({
    id: newId,
    type: 'COMPOSE',
    replyMode,
    title: composeTitle(replyMode, subject),
    originalMessageId: message.id,
    isHtml: message.htmlBody !== null && message.htmlBody !== '',
    message: message,
    initialText
  });

  activeTabId.value = newId;
}
provide(/* key */ 'replyFunction', /* value */ openReply)


function openTabsNew() {
  const newId = crypto.randomUUID();
  openTabs.value.push({
    id: newId,
    replyMode: 'new',
    type: 'COMPOSE',
    title: `Nouveau message`,
    originalMessageId: '',
    isHtml: true,
    message: null

  });
  activeTabId.value = newId;
}


const closeTab = (id: string): void => {
  openTabs.value = openTabs.value.filter(t => t.id !== id);
  if (activeTabId.value === id) {
    activeTabId.value = openTabs.value.length ? openTabs.value[0].id : null;
  }
}

// Quand l'utilisateur a cliqué sur "Enregistrer" dans la modale
function onConfigUpdated(newConfig: AppConfig) {
  // Settings do not edit favorite lists (the backend keeps them too).
  config.value = { ...newConfig, favorite_lists: newConfig.favorite_lists ?? config.value?.favorite_lists };
  pageSize.value = config.value.limit 
  searchResetPage();
  // Optionnel : Relancer un scanFolders ou recharger la racine si root_mail_dir a changé
}

const selectedIds = ref<Set<string>>(new Set());
const lastSelectedIndex = ref<number | null>(null);

// Pour le bouton "Select All"
const selectAll = () => {
  selectedIds.value = new Set(messages.value.map(m => m.id));
};

// Fonction de clic gérant Shift et Ctrl/Cmd
/** Clic du milieu sur une ligne : comme un double-clic (fil sélectionné, gardé dans son onglet). */
function openRowInTab(msg: Message, index: number) {
  selectedIds.value = new Set([msg.id]);
  lastSelectedIndex.value = index;
  selectMessage(msg.id);
}

const handleRowClick = (event: MouseEvent, msg: any, index: number) => {
  const newSelection = new Set(selectedIds.value);

  if (event.shiftKey && lastSelectedIndex.value !== null) {
    // SÉLECTION PAR PLAGE (Shift)
    newSelection.clear(); // Optionnel : on efface la sélection précédente pour ne garder que la plage

    const start = Math.min(index, lastSelectedIndex.value);
    const end = Math.max(index, lastSelectedIndex.value);

    for (let i = start; i <= end; i++) {
      newSelection.add(messages.value[i].id);
    }
  }
  else if (event.ctrlKey || event.metaKey) {
    // SÉLECTION UNITAIRE (Ctrl ou Cmd)
    if (newSelection.has(msg.id)) {
      newSelection.delete(msg.id);
    } else {
      newSelection.add(msg.id);
    }
    lastSelectedIndex.value = index;
  }
  else {
    // CLIC NORMAL (Sélection unique)
    newSelection.clear();
    newSelection.add(msg.id);
    lastSelectedIndex.value = index;

    // On met à jour l'ID du message à lire dans le volet 3
    selectedMessageId.value = msg.id;
    if (searchQuery.value === DRAFTS_QUERY) openThreadDraft(msg.id);
    else openThread(msg.id, true);
  }

  // On remplace le Set pour déclencher la réactivité Vue
  selectedIds.value = newSelection;
};

// --- Logique du Menu Contextuel ---
const contextMenu = ref({
  show: false,
  x: 0,
  y: 0,
  targetTabId: null as string | null
})

// Ouvre le menu au clic droit
const openContextMenu = (event: MouseEvent, tabId: string) => {
  contextMenu.value = {
    show: true,
    x: event.clientX,
    y: event.clientY,
    targetTabId: tabId
  }
}

// Ferme le menu
const closeContextMenu = () => {
  contextMenu.value.show = false
}

// Écouteur global pour fermer le menu quand on clique ailleurs
onUnmounted(() => {
  document.removeEventListener('click', closeContextMenu);
  unlistenOpenThread?.();
  unlistenOutbox?.();
  unlistenDrafts?.();
  unlistenTrash?.();
  if (unlistenMailSync) {
    unlistenMailSync();
  }  
})



// --- Actions de fermeture par lot ---

const closeAllTabs = () => {
  openTabs.value = []
  activeTabId.value = null
}

const closeTabsToRight = (targetId: string) => {
  const index = openTabs.value.findIndex(t => t.id === targetId)
  if (index !== -1) {
    // On garde uniquement les éléments de 0 jusqu'à l'index inclus
    openTabs.value = openTabs.value.slice(0, index + 1)
    
    // Si l'onglet actif faisait partie de ceux supprimés, on rend le targetId actif
    if (!openTabs.value.find(t => t.id === activeTabId.value)) {
      activeTabId.value = targetId
    }
  }
}

const closeTabsToLeft = (targetId: string) => {
  const index = openTabs.value.findIndex(t => t.id === targetId)
  if (index > 0) {
    // On garde uniquement les éléments à partir de l'index
    openTabs.value = openTabs.value.slice(index)
    
    // Si l'onglet actif faisait partie de ceux supprimés, on rend le targetId actif
    if (!openTabs.value.find(t => t.id === activeTabId.value)) {
      activeTabId.value = targetId
    }
  }
}
// Variable pour stocker le timer
let autoSearchTimer: ReturnType<typeof setTimeout> | null = null;

// Fonction qui annule l'ancien timer et en crée un nouveau de 2 minutes (120 000 ms)
function resetAutoSearchTimer() {
  if (autoSearchTimer) {
    clearTimeout(autoSearchTimer);
  }
  
  autoSearchTimer = setTimeout(() => {
    // On relance la recherche sans bloquer l'UI
    search();
  },  120_000); 
}

// Nettoyage à la fermeture
onUnmounted(() => {
  if (autoSearchTimer) clearTimeout(autoSearchTimer);
  if (draftsCleanupTimer) clearInterval(draftsCleanupTimer);
});

const deleteThread = async ()=> {

      await invoke('modify_thread_tag', {
      threadIds: [...selectedIds.value],
      tag: "deleted",
      action: 'add'
    })
    search();
    refreshTrashCount();
    selectedIds.value.clear()

}
const spamThread = async ()=> {

      await invoke('modify_thread_tag', {
      threadIds: [...selectedIds.value],
      tag: "spam",
      action: 'add'
    })
    search();
    selectedIds.value.clear()

}


const markAsRead = (messageId:string)=>{
  messages.value.forEach((msg) => {
    if (msg.id === messageId) {
      msg.tags = msg.tags.filter(tag => tag.toLowerCase() !== 'unread');
    }
  });
  refreshFolderCounts();
}

// --- Raccourcis clavier (table : composables/useKeyboardShortcuts.ts) ---
const searchInputRef = ref<HTMLInputElement | null>(null);
const showShortcutsHelp = ref(false);
// Résumé IA dans un onglet : il reste ouvert pendant qu'on lit les fils résumés.
function openSummaryTab() {
  const unread = messages.value.filter(m => m.tags.includes('unread'))
  const time = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' }).format(new Date())
  const id = crypto.randomUUID()
  openTabs.value.push({
    id,
    type: 'SUMMARY',
    replyMode: 'none',
    title: `✨ Résumé ${time}`,
    isHtml: true,
    message: null,
    summaryThreads: unread.map(m => ({ ...m, tags: [...m.tags] })),
  })
  activeTabId.value = id
}
// Fil chargé par chaque onglet de lecture, pour répondre au clavier (r / a / f).
const threadsByTab = new Map<string, ThreadDto[]>();

function moveCursor(delta: number) {
  if (messages.value.length === 0) return;
  const current = lastSelectedIndex.value ?? (delta > 0 ? -1 : messages.value.length);
  const index = Math.min(messages.value.length - 1, Math.max(0, current + delta));
  const msg = messages.value[index];
  selectedIds.value = new Set([msg.id]);
  lastSelectedIndex.value = index;
  selectedMessageId.value = msg.id;
  nextTick(() => messageListRef.value
    ?.querySelector(`[data-id="${CSS.escape(msg.id)}"]`)
    ?.scrollIntoView({ block: 'nearest' }));
}

const cursorMessage = () =>
  lastSelectedIndex.value !== null ? messages.value[lastSelectedIndex.value] : undefined;

function toggleCursorSelection() {
  const msg = cursorMessage();
  if (!msg) return;
  const next = new Set(selectedIds.value);
  if (next.has(msg.id)) next.delete(msg.id); else next.add(msg.id);
  selectedIds.value = next;
}

async function toggleReadSelection() {
  const ids = [...selectedIds.value];
  if (ids.length === 0) return;
  const selected = messages.value.filter(m => selectedIds.value.has(m.id));
  const markRead = selected.some(m => m.tags.includes('unread'));
  try {
    await invoke('modify_thread_tag', { threadIds: ids, tag: 'unread', action: markRead ? 'remove' : 'add' });
    selected.forEach(m => {
      m.tags = markRead ? m.tags.filter(t => t !== 'unread') : [...new Set([...m.tags, 'unread'])];
    });
    refreshFolderCounts();
  } catch (e) {
    error.value = String(e);
  }
}

// Sourdine : sur la sélection, sinon sur le fil sous le curseur.
async function toggleMuteSelection() {
  const selected = selectedIds.value.size
    ? messages.value.filter(m => selectedIds.value.has(m.id))
    : [cursorMessage()].filter((m): m is Message => !!m);
  if (!selected.length) return;
  const mute = !selected.every(m => m.tags.includes('muted'));
  try {
    await invoke('set_thread_muted', { threadIds: selected.map(m => m.id), muted: mute });
    selected.forEach(m => {
      m.tags = mute
        ? [...new Set([...m.tags.filter(t => t !== 'inbox'), 'muted'])]
        : m.tags.filter(t => t !== 'muted');
    });
  } catch (e) {
    error.value = String(e);
  }
}

// Dernier message (le plus récent) du fil ouvert dans l'onglet actif.
function latestMessageOfActiveThread(): MessageDto | undefined {
  const tab = openTabs.value.find(t => t.id === activeTabId.value);
  if (!tab || tab.type !== 'VIEW') return undefined;
  const all: MessageDto[] = [];
  const walk = (m: MessageDto) => { all.push(m); m.replies.forEach(walk); };
  threadsByTab.get(tab.id)?.forEach(t => t.roots.forEach(walk));
  return all.reduce<MessageDto | undefined>((a, m) => (!a || m.timestamp > a.timestamp ? m : a), undefined);
}

function replyFromKeyboard(mode: 'reply' | 'reply-all' | 'forward' | 'forward-attachment') {
  const msg = latestMessageOfActiveThread();
  if (msg) openReply(msg, msg.subject, mode);
}

function cycleTab(delta: number) {
  const tabs = openTabs.value;
  if (tabs.length === 0) return;
  const i = tabs.findIndex(t => t.id === activeTabId.value);
  activeTabId.value = tabs[(i + delta + tabs.length) % tabs.length].id;
}

useKeyboardShortcuts({
  next: () => moveCursor(1),
  previous: () => moveCursor(-1),
  open: () => { const msg = cursorMessage(); if (msg) selectMessage(msg.id); },
  toggleSelection: toggleCursorSelection,
  selectAll,
  delete: () => { if (selectedIds.value.size) deleteThread(); },
  spam: () => { if (selectedIds.value.size) spamThread(); },
  toggleRead: toggleReadSelection,
  toggleMute: toggleMuteSelection,
  compose: openTabsNew,
  reply: () => replyFromKeyboard('reply'),
  replyAll: () => replyFromKeyboard('reply-all'),
  forward: () => replyFromKeyboard('forward'),
  forwardAttachment: () => replyFromKeyboard('forward-attachment'),
  focusSearch: () => { searchInputRef.value?.focus(); searchInputRef.value?.select(); },
  closeTab: () => { if (activeTabId.value) { threadsByTab.delete(activeTabId.value); closeTab(activeTabId.value); } },
  nextTab: () => cycleTab(1),
  previousTab: () => cycleTab(-1),
  escape: () => {
    closeContextMenu();
    showShortcutsHelp.value = false;
    if (document.activeElement === searchInputRef.value) searchInputRef.value?.blur();
  },
  help: () => { showShortcutsHelp.value = !showShortcutsHelp.value; },
  zoomIn: () => stepMailZoom(1),
  zoomOut: () => stepMailZoom(-1),
  zoomReset: resetMailZoom,
}, { isHelpOpen: () => showShortcutsHelp.value });

// Référence vers le conteneur scrollable
const messageListRef = ref<HTMLElement | null>(null);
const { hoverPreview, enter: enterRow, leave: leaveRow, WIDTH: hoverPreviewWidth } = useHoverPreview();

// Fonction pour recentrer sur le message sélectionné
async function scrollToSelectedMessage() {
  if (!selectedMessageId.value) return;

  // Attendre que Vue ait mis à jour le DOM avec la nouvelle liste
  await nextTick();

  if (messageListRef.value) {
    // Rechercher l'élément HTML correspondant à l'ID sélectionné
    const selectedEl = messageListRef.value.querySelector<HTMLElement>(
      `[data-id="${selectedMessageId.value}"]`
    );

    if (selectedEl) {
      // scrollIntoView avec block: 'center' centre l'élément verticalement
      selectedEl.scrollIntoView({
        block: 'center',
        behavior: 'auto' // Utilisez 'smooth' pour une animation fluide, ou 'auto' pour un saut instantané silencieux
      });
    }
  }
}

</script>

<template>
  <div class="flex h-screen w-screen overflow-hidden bg-gray-100 dark:bg-zinc-900 text-gray-900 dark:text-zinc-100">

    <!-- Volet 1: Navigation & Filtres -->
    <aside class="flex-shrink-0 border-r border-gray-200 dark:border-zinc-800 bg-white dark:bg-zinc-950 flex flex-col"
      :style="{ width: pane1Width + 'px' }">
      <!-- Search Section (NOW AT THE TOP) -->
      <div class="p-4 border-b border-gray-200 dark:border-zinc-800 bg-white dark:bg-zinc-950">
        <div class="text-xs font-semibold text-gray-500 uppercase tracking-wider mb-2 dark:text-zinc-400">Recherche</div>
        <div class="flex gap-2">
          <input ref="searchInputRef" v-model="searchQuery" @keyup.enter="searchResetPage()" placeholder="Rechercher dans les messages…"
            class="w-full px-3 py-2 text-sm border rounded-md bg-gray-50 dark:bg-zinc-900 border-gray-300 dark:border-zinc-700 focus:ring-2 focus:ring-blue-500 outline-none" />
          <button @click="searchResetPage()"
            class="px-3 py-2 bg-blue-600 text-white rounded-md hover:bg-blue-700 text-sm transition-colors">
            Chercher
          </button>
          <button v-if="config?.llm?.api_url && config?.llm?.model" type="button" data-natural-toggle
            @click="naturalSearchOpen = !naturalSearchOpen"
            :class="naturalSearchOpen ? 'bg-violet-600 text-white' : 'bg-violet-50 text-violet-700 hover:bg-violet-100 dark:bg-violet-900/30 dark:text-violet-300 dark:hover:bg-violet-900/50'"
            class="px-2 py-2 rounded-md border border-violet-200 text-sm dark:border-violet-800" title="Recherche en langage naturel (IA)">✨</button>
        </div>
        <NaturalSearch v-if="naturalSearchOpen" @run="runNaturalSearch" />
      </div>

      <!-- Folder Tree Section (NOW AT THE BOTTOM) -->
      <div class="flex-1 overflow-hidden flex flex-col">

        <div class="flex gap-2">
          <button @click="openTabsNew"
            class="flex items-center gap-2 bg-blue-600 text-white px-4 py-2 rounded-lg hover:bg-blue-700 transition-colors shadow-sm font-medium">
            <svg xmlns="http://www.w3.org/2000/svg" class="h-5 w-5" viewBox="0 0 20 20" fill="currentColor">
              <path d="M17.414 2.586a2 2 0 00-2.828 0L7 10.172V13h2.828l7.586-7.586a2 2 0 000-2.828z" />
              <path fill-rule="evenodd"
                d="M2 6a2 2 0 012-2h4a1 1 0 010 2H4v10h10v-4a1 1 0 112 0v4a2 2 0 01-2 2H4a2 2 0 01-2-2V6z"
                clip-rule="evenodd" />
            </svg>
            Nouveau message
          </button>
          <SettingsModal v-if="config" :config="config" @config-saved="onConfigUpdated" />
        </div>

        <div class="flex-1 overflow-y-auto">
          <FolderTree :nodes="folderTree" :selected-path="currentPath" :counts="unreadCounts" @folder-selected="onFolderSelected" />
          <button type="button" data-drafts-entry
            class="mx-3 mt-2 w-[calc(100%-1.5rem)] flex items-center gap-2 px-2 py-1.5 text-xs rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800"
            :class="searchQuery === DRAFTS_QUERY ? 'bg-blue-50 text-blue-700 dark:bg-zinc-800 dark:text-blue-300' : 'text-gray-700 dark:text-zinc-300'"
            title="Brouillons enregistrés (dossier Drafts des comptes)" @click="showDrafts">
            📝 Brouillons<span v-if="draftCount" class="ml-auto font-medium">{{ draftCount }}</span>
          </button>
          <button type="button" data-trash-entry
            class="mx-3 mt-1 w-[calc(100%-1.5rem)] flex items-center gap-2 px-2 py-1.5 text-xs rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800"
            :class="searchQuery === TRASH_QUERY ? 'bg-blue-50 text-blue-700 dark:bg-zinc-800 dark:text-blue-300' : 'text-gray-700 dark:text-zinc-300'"
            title="Messages supprimés (étiquette deleted)" @click="showTrash">
            🗑️ Corbeille<span v-if="trashCount" class="ml-auto font-medium">{{ trashCount }}</span>
          </button>
          <button type="button" data-contacts-entry
            class="mx-3 mt-1 w-[calc(100%-1.5rem)] flex items-center gap-2 px-2 py-1.5 text-xs rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800"
            :class="openTabs.find(t => t.id === activeTabId)?.type === 'CONTACTS' ? 'bg-blue-50 text-blue-700 dark:bg-zinc-800 dark:text-blue-300' : 'text-gray-700 dark:text-zinc-300'"
            title="Carnet d'adresses (vCard)" @click="openContactsTab">
            👥 Contacts
          </button>
          <button v-if="outboxCount" type="button" data-outbox-indicator
            class="mx-3 mt-2 w-[calc(100%-1.5rem)] flex items-center gap-2 px-2 py-1.5 text-xs rounded-md border"
            :class="outboxStopped ? 'border-red-200 bg-red-50 text-red-700 dark:border-red-800 dark:bg-red-900/30 dark:text-red-300' : 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-800 dark:bg-amber-900/30 dark:text-amber-300'"
            title="Messages non envoyés : réseau ou serveur indisponible" @click="openOutboxTab">
            📤 Envoi en attente ({{ outboxCount }})<span v-if="outboxStopped" class="ml-auto">{{ outboxStopped }} en échec</span>
          </button>
          <MailingLists :selected-tag="selectedListTag" :refresh-key="listsRefreshKey"
            :favorites="config?.favorite_lists ?? []"
            @favorites-changed="favs => { if (config) config.favorite_lists = favs }"
            @select="onListSelected" @changed="onListChanged" @compose="openComposePrefilled" />
          <div v-if="isScanning" class="p-4 text-center text-xs text-gray-500 dark:text-zinc-400">Analyse des dossiers…</div>
          <div v-else-if="error" class="p-4 text-center text-xs text-red-500">{{ error }}</div>
        </div>
      </div>
    </aside>

    <div
      class="w-1 bg-gray-200 dark:bg-zinc-800 hover:bg-blue-500 hover:w-1 cursor-col-resize z-10 transition-colors flex-shrink-0"
      @mousedown="startDrag('pane1')" @dblclick="resetPane('pane1')" title="Glisser pour redimensionner, double-clic pour la largeur par défaut"></div>

    <!-- Volet 2: Liste des Threads -->
    <section class="flex-shrink-0 flex flex-col bg-white dark:bg-zinc-900" :style="{ width: pane2Width + 'px' }">
      <!-- Header de la liste -->
<!-- Entête unifiée (Infos, Actions, Pagination) -->
      <div class="@container px-3 py-2 border-b border-gray-200 dark:border-zinc-800 bg-gray-50 dark:bg-zinc-900/50 flex justify-between items-center gap-2" data-list-toolbar>
        
        <!-- INFOS (Gauche) -->
        <div class="flex items-center gap-2 text-xs text-gray-600 dark:text-zinc-400 font-medium truncate">
          <span>{{ messages.length }} résultats</span>
          <span v-if="messages.length > 0" class="hidden sm:inline border-l border-gray-300 dark:border-zinc-700 pl-2">
            Page {{ currentPage }} / {{ totalPages }}
          </span>
        </div>

        <!-- BOUTONS (Droite) -->
        <div class="flex items-center gap-1">
          
          <!-- Refresh -->
          <button 
            @click="search()"
            title="Actualiser la liste"
            aria-label="Actualiser la liste"
            :disabled="isLoading"
            class="p-1.5 text-gray-600 dark:text-zinc-300 rounded hover:bg-gray-200 dark:hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
          >
            <svg class="w-4 h-4" :class="{'animate-spin': isLoading}" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
            </svg>
          </button>

          <!-- Résumé IA des fils non lus -->
          <button v-if="config?.llm?.api_url && config?.llm?.model"
            @click="openSummaryTab"
            title="Résumer les fils non lus de cette liste avec l'IA"
            class="p-1.5 text-purple-600 dark:text-purple-300 rounded hover:bg-purple-100 dark:hover:bg-zinc-700 transition-colors text-sm leading-none"
          >✨</button>

          <!-- Select All -->
          <button 
            @click="selectAll"
            title="Tout sélectionner (Ctrl+A)"
            aria-label="Tout sélectionner"
            class="p-1.5 text-gray-600 dark:text-zinc-300 rounded hover:bg-gray-200 dark:hover:bg-zinc-700 transition-colors"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
            </svg>
          </button>

          <!-- Supprimer / Spam : neutres au repos, couleur au survol, libellé si la colonne est assez large -->
          <button
            title="Supprimer la sélection (# ou Suppr)"
            aria-label="Supprimer la sélection"
            data-toolbar-delete
            @click="deleteThread"
            :disabled="selectedIds.size === 0"
            class="flex items-center gap-1 p-1.5 rounded transition-colors text-gray-600 dark:text-zinc-300 hover:bg-red-100 hover:text-red-700 dark:hover:bg-red-900/40 dark:hover:text-red-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent disabled:hover:text-gray-600 dark:disabled:hover:text-zinc-300"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
            </svg>
            <span class="hidden @[24rem]:inline text-xs">Supprimer</span>
            <span v-if="selectedIds.size > 1" class="text-xs font-bold">{{ selectedIds.size }}</span>
          </button>

          <button
            title="Marquer la sélection comme spam (!)"
            aria-label="Marquer la sélection comme spam"
            data-toolbar-spam
            @click="spamThread"
            :disabled="selectedIds.size === 0"
            class="flex items-center gap-1 p-1.5 rounded transition-colors text-gray-600 dark:text-zinc-300 hover:bg-orange-100 hover:text-orange-700 dark:hover:bg-orange-900/40 dark:hover:text-orange-300 disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent disabled:hover:text-gray-600 dark:disabled:hover:text-zinc-300"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path d="M12 2L3 7V12C3 16.4183 6.83929 20.1607 12 22C17.1607 20.1607 21 16.4183 21 12V7L12 2Z" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
              <path d="M10 10L14 14M14 10L10 14" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
            </svg>
            <span class="hidden @[24rem]:inline text-xs">Spam</span>
            <span v-if="selectedIds.size > 1" class="text-xs font-bold">{{ selectedIds.size }}</span>
          </button>


          <!-- Séparateur vertical discret -->
          <div class="w-px h-4 bg-gray-300 dark:bg-zinc-700 mx-1"></div>

          <!-- Pagination: Précédent -->
          <button
            @click="changePage(-1)"
            :disabled="currentPage === 1"
            title="Page précédente"
            class="p-1.5 text-gray-600 dark:text-zinc-300 rounded hover:bg-gray-200 dark:hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
            </svg>
          </button>

          <!-- Pagination: Suivant -->
          <button
            @click="changePage(1)"
            :disabled="currentPage * pageSize! >= totalResults"
            title="Page suivante"
            class="p-1.5 text-gray-600 dark:text-zinc-300 rounded hover:bg-gray-200 dark:hover:bg-zinc-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
            </svg>
          </button>

        </div>
      </div>
      <DraftsCleanup v-if="searchQuery === DRAFTS_QUERY" :open-draft-ids="openDraftIds"
        :default-days="config?.drafts_max_age_days" @done="onDraftsCleaned" />
      <TrashEmpty v-else-if="searchQuery === TRASH_QUERY" @done="onTrashEmptied" />
      <div ref="messageListRef"  class="flex-1 overflow-y-auto relative">
        <div v-if="isLoading" class="p-8 text-center text-gray-500 dark:text-zinc-400">Recherche…</div>
        <div v-else-if="error" class="p-8 text-center text-red-500">{{ error }}</div>

        <ul v-else class="divide-y divide-gray-100 dark:divide-zinc-800">
          <li v-for="(msg, index) in messages" :key="msg.id"
           :data-id="msg.id" :data-open="msg.id === openThreadId || undefined"
           @mouseenter="enterRow(msg, $event.currentTarget)" @mouseleave="leaveRow()"
           :aria-describedby="hoverPreview.visible && hoverPreview.msg?.id === msg.id ? 'thread-hover-preview' : undefined"
          @click="handleRowClick($event, msg, index)"
            @dblclick="selectMessage(msg.id)"
            @mousedown.middle.prevent
            @auxclick.prevent="$event.button === 1 && openRowInTab(msg, index)"
            class="relative cursor-pointer transition-colors border-l-4 group select-none" :class="[
              density === 'compact' ? 'px-3 py-1.5 pl-6' : 'p-4 pl-6',
              // 1. STYLE SÉLECTIONNÉ
              selectedIds.has(msg.id)
                ? 'bg-blue-100 dark:bg-blue-900/40 border-blue-500'

                // 1 bis. FIL OUVERT DANS L'ONGLET ACTIF
                : msg.id === openThreadId
                  ? 'bg-blue-50 dark:bg-blue-950/50 border-blue-500 hover:bg-blue-100 dark:hover:bg-blue-900/40'

                // 2. STYLE NON LU
                : msg.tags.includes('unread')
                  ? 'bg-white dark:bg-zinc-800/80 border-transparent hover:bg-gray-50 dark:hover:bg-zinc-700'

                  // 3. STYLE LU
                  : 'bg-gray-50/50 dark:bg-zinc-900 border-transparent hover:bg-gray-100 dark:hover:bg-zinc-800 text-gray-700 dark:text-zinc-300'
            ]">
            <!-- Indicateur Point Bleu (Unread) -->
            <div v-if="msg.tags.includes('unread') && !selectedIds.has(msg.id)"
              class="absolute left-1.5 top-1/2 -translate-y-1/2 w-2 h-2 bg-blue-500 rounded-full"></div>

            <div class="flex justify-between items-start gap-2" :class="density === 'compact' ? '' : 'mb-1'">
              <span v-if="density === 'compact'" class="w-40 shrink-0 truncate text-xs pt-0.5"
                :class="msg.tags.includes('unread') ? 'text-gray-900 dark:text-zinc-100 font-semibold' : 'text-gray-600 dark:text-zinc-400'"
                data-compact-from>{{ msg.from.replace(/\s*<[^>]*>\s*$/, '') || msg.from }}</span>
              <div class="truncate text-sm flex-1"
                :class="msg.tags.includes('unread') ? 'font-bold text-gray-900 dark:text-zinc-100' : 'font-normal text-gray-700 dark:text-zinc-300'">
                <span v-if="msg.tags.includes('flagged')" class="mr-1 text-amber-500" title="Suivi" aria-label="Suivi">★</span>
                <span v-if="msg.tags.includes('muted')" class="mr-1" title="Fil en sourdine" aria-label="En sourdine">🔕</span>{{ msg.subject }}
              </div>

              <div class="text-xs whitespace-nowrap flex items-center gap-1"
                :class="msg.tags.includes('unread') ? 'text-blue-600 dark:text-blue-400 font-semibold' : 'text-gray-600 dark:text-zinc-400'">
                <span v-if="msg.has_attachments" title="Pièces jointes" aria-label="Pièces jointes" data-attachment-icon>📎</span>
                {{ msg.date }}
              </div>
            </div>

            <div v-if="density !== 'compact'" class="text-xs truncate"
              :class="msg.tags.includes('unread') ? 'text-gray-700 dark:text-zinc-300' : 'text-gray-600 dark:text-zinc-400'">
              {{ msg.from }}
            </div>

            <div v-if="density !== 'compact' && visibleTags(msg.tags).length" class="flex flex-wrap gap-1 mt-1" data-tag-chips>
              <span v-for="chip in visibleTags(msg.tags)" :key="chip.tag" :title="chip.tag"
                class="px-1.5 py-px rounded text-[11px] leading-4 max-w-[12rem] truncate"
                :class="chip.list ? 'bg-violet-100 text-violet-800 dark:bg-violet-900/40 dark:text-violet-200' : 'bg-gray-200 text-gray-700 dark:bg-zinc-700 dark:text-zinc-200'">
                {{ chip.label }}
              </span>
            </div>

          </li>
        </ul>

        <div v-if="messages.length === 0 && !isLoading" class="p-8 text-center text-gray-500 dark:text-zinc-400">
          Aucun message ici.
        </div>
      </div>
    </section>

    <!-- Splitter 2 -->
    <div
      class="w-1 bg-gray-200 dark:bg-zinc-800 hover:bg-blue-500 hover:w-1 cursor-col-resize z-10 transition-colors flex-shrink-0"
      @mousedown="startDrag('pane2')" @dblclick="resetPane('pane2')" title="Glisser pour redimensionner, double-clic pour la largeur par défaut"></div>

    <!-- Volet 3: Vue du Thread & Message -->
     <main class="flex-1 min-w-[300px] flex flex-col bg-white dark:bg-zinc-950 border-l border-gray-200 dark:border-zinc-800 overflow-hidden relative">

      <!-- Tab Bar -->
      <div v-if="openTabs.length" role="tablist" aria-label="Onglets" class="flex overflow-x-auto bg-gray-100 dark:bg-zinc-900 border-b border-gray-200 dark:border-zinc-800">
        <!-- 
          AJOUT : @contextmenu.prevent pour intercepter le clic droit 
        -->
        <div 
          v-for="tab in openTabs" 
          :key="tab.id" 
          @click="activeTabId = tab.id"
          @dblclick="tab.preview = false"
          @mousedown.middle.prevent
          @auxclick.prevent="$event.button === 1 && (tab.preview = false)"
          role="tab" tabindex="0" :aria-selected="activeTabId === tab.id"
          @keydown.enter.prevent="activeTabId = tab.id"
          @contextmenu.prevent="openContextMenu($event, tab.id)"
          :class="['flex items-center px-3 py-2 text-xs cursor-pointer border-r border-gray-200 dark:border-zinc-800 transition-colors min-w-fit select-none',
            activeTabId === tab.id ? 'bg-white dark:bg-zinc-950 text-blue-600 dark:text-blue-400' : 'text-gray-600 hover:bg-gray-200 dark:hover:bg-zinc-800 dark:text-zinc-400']"
        >
          <span class="truncate max-w-[150px]" :class="{ italic: tab.preview }" :title="tab.preview ? `${tab.title} (aperçu : double-cliquez dans la liste pour le garder)` : tab.title">{{ tab.title }}</span>
          <button @click.stop="closeTab(tab.id)" class="ml-2 hover:text-red-500">×</button>
        </div>
      </div>

      <!-- Content Area -->
      <div class="flex-1 overflow-hidden">
        <template v-if="openTabs.length > 0">
          <div 
            v-for="tab in openTabs" 
            :key="tab.id" 
            v-show="tab.id === activeTabId" 
            class="h-full"
          >
            <!-- Gardez vos props telles quelles -->
            <MailDetail 
              v-if="tab.type === 'VIEW'" 
              :key="tab.threadId"
              :message-id="tab.threadId!" 
              :exclude="searchQuery.includes('tag:deleted') || searchQuery.includes('tag:spam')"
              @mark-as-read="markAsRead"
              @loaded="(details: ThreadDto[]) => threadsByTab.set(tab.id, details)"
            />
            <OutboxView v-else-if="tab.type === 'OUTBOX'" />
            <ContactsView v-else-if="tab.type === 'CONTACTS'" @compose="openComposePrefilled" />
            <InboxSummary
              v-else-if="tab.type === 'SUMMARY'"
              :messages="tab.summaryThreads ?? []"
              @open="selectMessage"
            />
            <ComposeView 
              v-else 
              :config="config" 
              @close="closeTab" 
              :message="tab.message" 
              :reply-mode="tab.replyMode"
              :initial-text="tab.initialText"
              :prefill="tab.prefill"
              :isHtml="tab.isHtml" 
              :message-id="tab.originalMessageId!" 
              :tabs-id="tab.id" 
              :draft-id="tab.draftId"
              @draft-saved="(tabId: string, draftId: string) => { const t = openTabs.find(x => x.id === tabId); if (t) t.draftId = draftId }"
            />
          </div>
        </template>
        <div v-else class="h-full flex items-center justify-center text-gray-500 italic p-8 text-center dark:text-zinc-400">
          Cliquez sur un fil pour le lire. Double-clic ou clic du milieu pour le garder dans un onglet.
        </div>
      </div>

      <!-- Menu Contextuel (Téléporté au niveau du body pour éviter d'être coupé par overflow-hidden) -->
      <Teleport to="body">
        <div 
          v-if="contextMenu.show" 
          :style="{ top: contextMenu.y + 'px', left: contextMenu.x + 'px' }" 
          class="fixed z-[100] w-48 py-1 bg-white dark:bg-zinc-800 border border-gray-200 dark:border-zinc-700 rounded-md shadow-xl text-sm"
          @contextmenu.prevent
        >
          <button 
            @click="closeAllTabs" 
            class="w-full text-left px-4 py-2 text-gray-700 dark:text-zinc-200 hover:bg-gray-100 dark:hover:bg-zinc-700 transition-colors"
          >
            Fermer tout
          </button>
          
          <div class="h-px bg-gray-200 dark:bg-zinc-700 my-1"></div>
          
          <button 
            @click="closeTabsToRight(contextMenu.targetTabId!)" 
            class="w-full text-left px-4 py-2 text-gray-700 dark:text-zinc-200 hover:bg-gray-100 dark:hover:bg-zinc-700 transition-colors"
          >
            Fermer les onglets à droite
          </button>
          
          <button 
            @click="closeTabsToLeft(contextMenu.targetTabId!)" 
            class="w-full text-left px-4 py-2 text-gray-700 dark:text-zinc-200 hover:bg-gray-100 dark:hover:bg-zinc-700 transition-colors"
          >
            Fermer les onglets à gauche
          </button>
        </div>
      </Teleport>

    </main>
    <ShortcutsHelp v-if="showShortcutsHelp" @close="showShortcutsHelp = false" />
    <ThreadHoverPreview :state="hoverPreview" :width="hoverPreviewWidth" />

  </div>
</template>

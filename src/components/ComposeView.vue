<template>
  <div @keydown.ctrl.enter.prevent="sendFromKeyboard" @keydown.meta.enter.prevent="sendFromKeyboard" class="flex flex-col h-full bg-white shadow-lg rounded-lg overflow-hidden border border-gray-200 dark:bg-zinc-900 dark:border-zinc-800">
    <!-- Header/Topbar -->
    <div class="flex items-center justify-between px-4 py-3 bg-gray-50 border-b border-gray-200 dark:bg-zinc-800/50 dark:border-zinc-800">
      <h2 class="text-lg font-semibold text-gray-700 dark:text-zinc-300">
        {{ originMode === 'forward' ? 'Transférer' : originMode === 'forward-attachment' ? 'Transférer en pièce jointe' : originMode === 'reply' ? 'Répondre' : originMode === 'reply-all' ? 'Répondre à tous' : originMode === 'editasnew' ? 'Éditer comme nouveau' : 'Nouveau message' }}
      </h2>
      <div class="flex items-center gap-2">
        <span v-if="draftSaving || draftSavedAt || draftError" data-draft-status
          class="text-xs" :class="draftError ? 'text-red-600 dark:text-red-400' : 'text-gray-500 dark:text-zinc-400'"
          :title="draftError || 'Enregistré dans le dossier des brouillons du compte'">
          {{ draftError ? 'Brouillon non enregistré' : draftSaving ? 'Enregistrement du brouillon…' : `Brouillon enregistré à ${draftSavedAt!.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })}` }}
        </span>
        <button v-if="draftId" type="button" @click="discardDraft" data-draft-discard
          class="px-3 py-1 text-sm text-red-600 bg-white border border-gray-300 rounded hover:bg-red-50 transition-colors dark:text-red-400 dark:bg-zinc-900 dark:border-zinc-700 dark:hover:bg-red-900/30"
          title="Supprimer ce brouillon et fermer">
          Supprimer le brouillon
        </button>
        <button @click="close" data-compose-close
          class="px-3 py-1 text-sm text-gray-600 bg-white border border-gray-300 rounded hover:bg-gray-100 transition-colors dark:text-zinc-400 dark:bg-zinc-900 dark:border-zinc-700 dark:hover:bg-zinc-800"
          :title="isEmpty() ? 'Fermer sans enregistrer' : 'Fermer ; le message est gardé dans les brouillons'">
          Fermer
        </button>
        <button @click="sendEmail" :disabled="isSending || !form.to"
          class="px-4 py-1 text-sm text-white bg-blue-600 rounded hover:bg-blue-700 transition-colors disabled:opacity-50 disabled:cursor-not-allowed">
          {{ isSending ? 'Envoi...' : 'Envoyer' }}
        </button>
      </div>
    </div>

    <!-- Résultat de l'envoi -->
    <div v-if="errorMsg" role="alert" data-compose-error class="px-4 py-2 text-sm text-red-700 bg-red-50 border-b border-red-200 dark:text-red-300 dark:bg-red-900/30 dark:border-red-800">{{ errorMsg }}</div>
    <div v-else-if="successMsg" role="status" data-compose-status class="px-4 py-2 text-sm border-b"
      :class="successMsg.includes('boîte d\'envoi') ? 'text-amber-800 bg-amber-50 border-amber-200' : 'text-green-700 bg-green-50 border-green-200'">{{ successMsg }}</div>

    <!-- Formulaire (Champs d'entête) -->
    <div class="flex flex-col px-4 py-2 space-y-2 border-b border-gray-200 bg-gray-50 text-sm dark:border-zinc-800 dark:bg-zinc-800/50">

      <!-- Compte expéditeur -->
      <div class="flex items-center">
        <label class="w-20 font-medium text-gray-500 text-right pr-4 dark:text-zinc-400">De</label>
        <select v-model="form.account" class="flex-1 bg-transparent border-none focus:ring-0 text-gray-800 p-1 dark:text-zinc-100">
          <option v-for="account in accounts" :key="account.id" :value="account.id">
            {{ account.label }} ({{ account.email }})
          </option>
        </select>
      </div>

      <!-- À (To) -->
      <div class="flex items-center">
        <label class="w-20 font-medium text-gray-500 text-right pr-4 dark:text-zinc-400">À</label>
        <div :ref="(el) => setContainerRef(el, 'to')"
          class="relative flex flex-wrap items-center gap-1 p-1 rounded-md dark:bg-zinc-800 focus-within:ring-2 focus-within:ring-blue-500 transition-all w-full">
          <!-- Pills -->
          <div v-for="addr in recipients['to']" :key="addr.email"
            class="flex items-center gap-1 px-2 py-1 text-blue-700 dark:bg-blue-900 dark:text-blue-300 rounded-full text-xs">
            {{ addr.name || addr.email }}
            <button @click="removeRecipient('to', addr.email)" class="hover:text-blue-900">×</button>
          </div>

          <input v-model="queries['to']" @input="onInputChanged('to')" @keydown.enter.prevent="completeAddress('to')" @keydown="onSeparatorKey('to', $event)"
            @paste="onPasteAddresses('to', $event)" @blur="onRecipientBlur('to')"
            @keydown.down.prevent="highlightNext('to')" @keydown.up.prevent="highlightPrev('to')"
            class="flex-1 outline-none bg-transparent text-sm" />

          <!-- Dropdown -->
          <ul v-if="suggestions['to'].length"
            class="absolute z-50 w-64 bg-white dark:bg-zinc-800 border rounded-md shadow-lg max-h-60 overflow-y-auto"
            :style="getDropdownStyle()">
            <li v-for="(s, index) in suggestions['to']" :key="s.email" @click="selectAddress('to', s)" :class="['p-2 text-sm cursor-pointer hover:bg-blue-50 dark:hover:bg-zinc-700 transition-colors',
              highlightedIndex['to'] === index ? 'bg-blue-100 dark:bg-zinc-700' : '']">
              <div class="font-medium">{{ s.name || s.email }}</div>
              <div v-if="s.name && s.name !== s.email" class="text-xs text-gray-500 dark:text-zinc-400">{{ s.email }}</div>
            </li>
          </ul>
        </div>
        
      </div>

      <!-- Cc -->
      <div class="flex items-center">
        <label class="w-20 font-medium text-gray-500 text-right pr-4 dark:text-zinc-400">Cc</label>
        <div :ref="(el) => setContainerRef(el, 'cc')"
          class="relative flex flex-wrap items-center gap-1 p-1 rounded-md dark:bg-zinc-800 focus-within:ring-2 focus-within:ring-blue-500 transition-all w-full">
          <!-- Pills -->
          <div v-for="addr in recipients['cc']" :key="addr.email"
            class="flex items-center gap-1 px-2 py-1 text-blue-700 dark:bg-blue-900 dark:text-blue-300 rounded-full text-xs">
            {{ addr.name || addr.email }}
            <button @click="removeRecipient('cc', addr.email)" class="hover:text-blue-900">×</button>
          </div>

          <input v-model="queries['cc']" @input="onInputChanged('cc')" @keydown.enter.prevent="completeAddress('cc')" @keydown="onSeparatorKey('cc', $event)"
            @paste="onPasteAddresses('cc', $event)" @blur="onRecipientBlur('cc')"
            @keydown.down.prevent="highlightNext('cc')" @keydown.up.prevent="highlightPrev('cc')"
            class="flex-1 outline-none bg-transparent text-sm" />

          <!-- Dropdown -->
          <ul v-if="suggestions['cc'].length"
            class="absolute z-50 w-64 bg-white dark:bg-zinc-800 border rounded-md shadow-lg max-h-60 overflow-y-auto"
            :style="getDropdownStyle()">
            <li v-for="(s, index) in suggestions['cc']" :key="s.email" @click="selectAddress('cc', s)" :class="['p-2 text-sm cursor-pointer hover:bg-blue-50 dark:hover:bg-zinc-700 transition-colors',
              highlightedIndex['cc'] === index ? 'bg-blue-100 dark:bg-zinc-700' : '']">
              <div class="font-medium">{{ s.name || s.email }}</div>
              <div v-if="s.name && s.name !== s.email" class="text-xs text-gray-500 dark:text-zinc-400">{{ s.email }}</div>
            </li>
          </ul>
        </div>

      </div>

      <!-- Bcc -->
      <div class="flex items-center" v-show="showBcc">
        <label class="w-20 font-medium text-gray-500 text-right pr-4 dark:text-zinc-400">Cci</label>
        <div :ref="(el) => setContainerRef(el, 'bcc')"
          class="relative flex flex-wrap items-center gap-1 p-1 rounded-md dark:bg-zinc-800 focus-within:ring-2 focus-within:ring-blue-500 transition-all w-full">
          <!-- Pills -->
          <div v-for="addr in recipients['bcc']" :key="addr.email"
            class="flex items-center gap-1 px-2 py-1 text-blue-700 dark:bg-blue-900 dark:text-blue-300 rounded-full text-xs">
            {{ addr.name || addr.email }}
            <button @click="removeRecipient('bcc', addr.email)" class="hover:text-blue-900">×</button>
          </div>

          <input v-model="queries['bcc']" @input="onInputChanged('bcc')" @keydown.enter.prevent="completeAddress('bcc')" @keydown="onSeparatorKey('bcc', $event)"
            @paste="onPasteAddresses('bcc', $event)" @blur="onRecipientBlur('bcc')"
            @keydown.down.prevent="highlightNext('bcc')" @keydown.up.prevent="highlightPrev('bcc')"
            class="flex-1 outline-none bg-transparent text-sm" />

          <!-- Dropdown -->
          <ul v-if="suggestions['bcc'].length"
            class="absolute z-50 w-64 bg-white dark:bg-zinc-800 border rounded-md shadow-lg max-h-60 overflow-y-auto"
            :style="getDropdownStyle()">
            <li v-for="(s, index) in suggestions['bcc']" :key="s.email" @click="selectAddress('bcc', s)" :class="['p-2 text-sm cursor-pointer hover:bg-blue-50 dark:hover:bg-zinc-700 transition-colors',
              highlightedIndex['bcc'] === index ? 'bg-blue-100 dark:bg-zinc-700' : '']">
              <div class="font-medium">{{ s.name || s.email }}</div>
              <div v-if="s.name && s.name !== s.email" class="text-xs text-gray-500 dark:text-zinc-400">{{ s.email }}</div>
            </li>
          </ul>
        </div>
      </div>

      <!-- Sujet et actions -->
      <div class="flex items-center pt-2 border-t border-gray-200 dark:border-zinc-800">
        <label class="w-20 font-medium text-gray-500 text-right pr-4 dark:text-zinc-400">Sujet</label>
        <input v-model="form.subject" type="text"
          class="flex-1 font-semibold bg-transparent border-none focus:ring-0 text-gray-800 p-1 dark:text-zinc-100" />

        <div v-if="editor" class="flex items-center space-x-3 ml-2">

          <div role="radiogroup" aria-label="Format du message" data-format-toggle
            class="inline-flex rounded-md border border-gray-300 overflow-hidden text-xs dark:border-zinc-700">
            <button type="button" role="radio" :aria-checked="htmlMode" title="Message mis en forme (HTML)"
              class="px-2 py-1 transition-colors"
              :class="htmlMode ? 'bg-blue-600 text-white' : 'text-gray-600 hover:bg-gray-100 dark:text-zinc-400 dark:hover:bg-zinc-800'"
              @click="setFormat(true)">HTML</button>
            <button type="button" role="radio" :aria-checked="!htmlMode" title="Texte brut, sans mise en forme"
              class="px-2 py-1 border-l border-gray-300 transition-colors dark:border-zinc-700"
              :class="!htmlMode ? 'bg-blue-600 text-white' : 'text-gray-600 hover:bg-gray-100 dark:text-zinc-400 dark:hover:bg-zinc-800'"
              @click="setFormat(false)">Texte</button>
          </div>

                                <select v-if="editor && !htmlMode && config?.lthostport && config?.lthostport !==''" v-model="spellLanguage" class="text-xs border border-gray-300 rounded p-1 dark:border-zinc-700">
              <option value="fr">Français</option>
              <option value="en-US">English</option>
            </select>

            <button v-if="editor && !htmlMode && config?.lthostport && config?.lthostport !==''" @click="checkSpelling" :disabled="isCheckingSpelling || !props.config?.lthostport"
              class="px-3 py-1.5 text-sm bg-blue-50 text-blue-700 hover:bg-blue-100 rounded-md transition-colors dark:bg-blue-900/30 dark:text-blue-300 dark:hover:bg-blue-900/50">
              {{ isCheckingSpelling ? 'Vérification...' : "Vérifier l'orthographe" }}
            </button>


          <button @click="showBcc = !showBcc" class="text-xs text-gray-500 hover:text-blue-600 transition-colors dark:text-zinc-400">
            {{ showBcc ? 'Cacher Cci' : 'Ajouter Cci' }}
          </button>

          <!-- Bouton Ajouter une pièce jointe -->
          <button @click="addAttachments"
            class="flex items-center text-xs text-gray-500 hover:text-blue-600 transition-colors dark:text-zinc-400"
            title="Ajouter une pièce jointe">
            <svg class="w-4 h-4 mr-1" fill="none" stroke="currentColor" viewBox="0 0 24 24"
              xmlns="http://www.w3.org/2000/svg">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                d="M15.172 7l-6.586 6.586a2 2 0 102.828 2.828l6.414-6.586a4 4 0 00-5.656-5.656l-6.415 6.585a6 6 0 108.486 8.486L20.5 13">
              </path>
            </svg>
            Joindre
          </button>
        </div>
      </div>
    </div>

    <!-- Zone des pièces jointes -->
    <div v-if="attachments.length > 0" class="flex flex-wrap gap-2 px-4 py-2 bg-gray-100 border-b border-gray-200 dark:bg-zinc-800 dark:border-zinc-800">
      <div v-for="(file, index) in attachments" :key="file.path"
        class="flex items-center bg-white border border-gray-300 rounded px-2 py-1 text-xs text-gray-700 shadow-sm dark:bg-zinc-900 dark:border-zinc-700 dark:text-zinc-300">
        <svg class="w-3 h-3 text-gray-500 mr-1.5 dark:text-zinc-400" fill="none" stroke="currentColor" viewBox="0 0 24 24"
          xmlns="http://www.w3.org/2000/svg">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
            d="M15.172 7l-6.586 6.586a2 2 0 102.828 2.828l6.414-6.586a4 4 0 00-5.656-5.656l-6.415 6.585a6 6 0 108.486 8.486L20.5 13">
          </path>
        </svg>
        <span class="truncate max-w-[150px]" :title="file.path">{{ file.name }}</span>
        <button @click="removeAttachment(index)"
          class="ml-2 text-red-400 hover:text-red-600 font-bold focus:outline-none">
          &times;
        </button>
      </div>
    </div>

    <!-- Zone de texte (Body) -->
    <!-- Zone de texte (Body) -->
    <div class="flex-1 relative bg-white flex flex-col min-h-0 dark:bg-zinc-900">



      <!-- Conteneur principal -->
      <div class="flex-1 flex flex-row mt-2 overflow-hidden gap-4">

        <!-- Conteneur GLOBAL Éditeur -->
        <div class="flex-1 border border-gray-300 rounded-md overflow-hidden bg-white flex flex-col dark:border-zinc-700 dark:bg-zinc-900">

          <!-- Barre d'outils Tiptap (Masquée si isHtml est faux) -->
          <div v-if="htmlMode && editor" role="toolbar" aria-label="Mise en forme" data-compose-toolbar
            class="relative flex flex-wrap items-center gap-0.5 p-1.5 border-b border-gray-200 bg-gray-50 flex-shrink-0 z-20 dark:border-zinc-800 dark:bg-zinc-800/50">
            <button type="button" :class="tbClass(false)" title="Annuler (Ctrl+Z)" aria-label="Annuler"
              :disabled="!editor.can().undo()" @click="editor.chain().focus().undo().run()">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M9 15 3 9l6-6M3 9h12a6 6 0 0 1 0 12h-3"/></svg>
            </button>
            <button type="button" :class="tbClass(false)" title="Rétablir (Ctrl+Maj+Z)" aria-label="Rétablir"
              :disabled="!editor.can().redo()" @click="editor.chain().focus().redo().run()">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="m15 15 6-6-6-6m6 6H9a6 6 0 0 0 0 12h3"/></svg>
            </button>
            <div class="w-px h-5 bg-gray-300 mx-1 dark:bg-zinc-600"></div>

            <button type="button" :class="tbClass(editor.isActive('heading', { level: 1 }))" class="font-bold" title="Titre 1" aria-label="Titre 1"
              @click="editor.chain().focus().toggleHeading({ level: 1 }).run()">H1</button>
            <button type="button" :class="tbClass(editor.isActive('heading', { level: 2 }))" class="font-bold" title="Titre 2" aria-label="Titre 2"
              @click="editor.chain().focus().toggleHeading({ level: 2 }).run()">H2</button>
            <div class="w-px h-5 bg-gray-300 mx-1 dark:bg-zinc-600"></div>

            <button type="button" :class="tbClass(editor.isActive('bold'))" class="font-bold" title="Gras (Ctrl+B)" aria-label="Gras"
              @click="editor.chain().focus().toggleBold().run()">B</button>
            <button type="button" :class="tbClass(editor.isActive('italic'))" class="italic font-serif" title="Italique (Ctrl+I)" aria-label="Italique"
              @click="editor.chain().focus().toggleItalic().run()">I</button>
            <button type="button" :class="tbClass(editor.isActive('underline'))" class="underline" title="Souligné (Ctrl+U)" aria-label="Souligné"
              @click="editor.chain().focus().toggleUnderline().run()">U</button>
            <button type="button" :class="tbClass(editor.isActive('strike'))" class="line-through" title="Barré" aria-label="Barré"
              @click="editor.chain().focus().toggleStrike().run()">S</button>

            <!-- Couleur du texte -->
            <div class="relative">
              <button type="button" :class="tbClass(colorMenuOpen)" class="flex-col !gap-0" title="Couleur du texte" aria-label="Couleur du texte"
                :aria-expanded="colorMenuOpen" @click.stop="colorMenuOpen = !colorMenuOpen">
                <span class="leading-none font-semibold">A</span>
                <span class="block w-4 h-1 rounded-sm" :style="{ backgroundColor: editor.getAttributes('textStyle').color || 'currentColor' }"></span>
              </button>
              <div v-if="colorMenuOpen" data-color-menu @click.stop
                class="absolute left-0 top-full mt-1 z-30 flex gap-1 p-1.5 bg-white border border-gray-200 rounded-md shadow-lg dark:bg-zinc-900 dark:border-zinc-700">
                <button v-for="c in TEXT_COLORS" :key="c.value" type="button" :title="c.label" :aria-label="c.label"
                  class="w-5 h-5 rounded-full border border-gray-300 dark:border-zinc-600" :style="{ backgroundColor: c.value }"
                  @click="applyColor(c.value)"></button>
                <button type="button" title="Couleur par défaut" aria-label="Couleur par défaut"
                  class="w-5 h-5 rounded-full border border-gray-300 text-[10px] leading-none text-gray-500 dark:border-zinc-600 dark:text-zinc-400"
                  @click="applyColor(null)">×</button>
              </div>
            </div>
            <button type="button" :class="tbClass(editor.isActive('highlight'))" title="Surligner" aria-label="Surligner"
              @click="editor.chain().focus().toggleHighlight({ color: HIGHLIGHT_COLOR }).run()">
              <span class="px-0.5 rounded-sm text-gray-900" :style="{ backgroundColor: HIGHLIGHT_COLOR }">ab</span>
            </button>
            <div class="w-px h-5 bg-gray-300 mx-1 dark:bg-zinc-600"></div>

            <button v-for="a in ALIGNMENTS" :key="a.value" type="button" :class="tbClass(editor.isActive({ textAlign: a.value }))"
              :title="a.label" :aria-label="a.label" @click="editor.chain().focus().setTextAlign(a.value).run()">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" :d="a.path"/></svg>
            </button>
            <div class="w-px h-5 bg-gray-300 mx-1 dark:bg-zinc-600"></div>

            <button type="button" :class="tbClass(editor.isActive('bulletList'))" title="Liste à puces" aria-label="Liste à puces"
              @click="editor.chain().focus().toggleBulletList().run()">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" d="M9 6h11M9 12h11M9 18h11"/><circle cx="4" cy="6" r="1" fill="currentColor"/><circle cx="4" cy="12" r="1" fill="currentColor"/><circle cx="4" cy="18" r="1" fill="currentColor"/></svg>
            </button>
            <button type="button" :class="tbClass(editor.isActive('orderedList'))" title="Liste numérotée" aria-label="Liste numérotée"
              @click="editor.chain().focus().toggleOrderedList().run()">1.</button>
            <button type="button" :class="tbClass(editor.isActive('blockquote'))" title="Citation" aria-label="Citation"
              @click="editor.chain().focus().toggleBlockquote().run()">
              <svg class="w-4 h-4" fill="currentColor" viewBox="0 0 24 24"><path d="M7 7h4v4c0 3-1.5 5-4 6l-.7-1.2C7.8 15 8.5 13.7 8.6 12H7V7Zm8 0h4v4c0 3-1.5 5-4 6l-.7-1.2c1.5-.8 2.2-2.1 2.3-3.8H15V7Z"/></svg>
            </button>
            <div class="w-px h-5 bg-gray-300 mx-1 dark:bg-zinc-600"></div>

            <button type="button" :class="tbClass(editor.isActive('link') || linkPopover.show)" title="Lien (Ctrl+K)" aria-label="Lien"
              data-link-button @click.stop="openLinkPopover">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/></svg>
            </button>
            <button type="button" :class="tbClass(false)" title="Insérer une image" aria-label="Insérer une image"
              @click="imageInput?.click()">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.5"/><path stroke-linejoin="round" d="m21 16-5-5-9 9"/></svg>
            </button>
            <input ref="imageInput" type="file" class="hidden" multiple :accept="INLINE_IMAGE_TYPES.join(',')" @change="onImageInput" />
            <button type="button" :class="tbClass(false)" title="Effacer la mise en forme" aria-label="Effacer la mise en forme"
              @click="clearFormatting">
              <svg class="w-4 h-4" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M6 5h12M12 5l-3 14M4 20 20 4"/></svg>
            </button>

            <div class="flex items-center gap-1 ml-auto">
              <select v-model="spellLanguage" class="text-xs border border-gray-300 rounded p-1 dark:border-zinc-700">
                <option value="fr">Français</option>
                <option value="en-US">English</option>
              </select>

              <button type="button" @click="checkSpelling" :disabled="isCheckingSpelling || !props.config?.lthostport"
                class="px-3 py-1.5 text-sm bg-blue-50 text-blue-700 hover:bg-blue-100 rounded-md transition-colors dark:bg-blue-900/30 dark:text-blue-300 dark:hover:bg-blue-900/50">
                {{ isCheckingSpelling ? 'Vérification...' : "Vérifier l'orthographe" }}
              </button>
            </div>

            <!-- Popover de lien -->
            <div v-if="linkPopover.show" data-link-popover @click.stop
              class="absolute left-2 top-full mt-1 z-30 flex flex-wrap items-center gap-2 p-2 w-[min(28rem,calc(100%-1rem))] bg-white border border-gray-200 rounded-md shadow-lg dark:bg-zinc-900 dark:border-zinc-700">
              <input ref="linkInput" v-model="linkPopover.url" type="text" inputmode="url" placeholder="https://… ou adresse e-mail"
                aria-label="Adresse du lien" @keydown.enter.prevent="applyLink" @keydown.esc.prevent="closeLinkPopover(true)"
                class="flex-1 min-w-0 px-2 py-1 text-sm border border-gray-300 rounded bg-transparent text-gray-800 focus:outline-none focus:ring-2 focus:ring-blue-500 dark:border-zinc-700 dark:text-zinc-100" />
              <button type="button" class="px-2 py-1 text-xs text-white bg-blue-600 rounded hover:bg-blue-700" @click="applyLink">Appliquer</button>
              <button v-if="linkPopover.editing" type="button" class="px-2 py-1 text-xs text-red-600 rounded hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-900/30" @click="removeLink">Retirer</button>
              <button type="button" class="px-2 py-1 text-xs text-gray-600 rounded hover:bg-gray-100 dark:text-zinc-400 dark:hover:bg-zinc-800" @click="closeLinkPopover(true)">Annuler</button>
              <p v-if="linkPopover.error" class="w-full text-xs text-red-600 dark:text-red-400">{{ linkPopover.error }}</p>
            </div>
          </div>
          <div v-if="imageError" role="alert" data-image-error class="px-3 py-1 text-xs text-red-700 bg-red-50 border-b border-red-200 dark:text-red-300 dark:bg-red-900/30 dark:border-red-800">{{ imageError }}</div>


          <!-- ZONE DE TEXTE ET CALQUES (RELATIVE) -->
          <!-- ref="editorAreaRef" est appliqué ici pour calculer les coordonnées justes sous la toolbar -->
          <div ref="editorAreaRef" class="relative flex-1 w-full min-h-0">

            <!-- Zone d'édition Tiptap (Étirée aux 4 coins via absolute inset-0) -->
            <editor-content :editor="editor" class="absolute inset-0 overflow-y-auto outline-none tiptap-container"
              :class="{ 'is-plain-text': !htmlMode }" />

            <!-- Calques des erreurs LT (Étirés aussi) -->
            <div class="absolute inset-0 pointer-events-none overflow-hidden z-10">
              <div v-for="(overlay, i) in errorOverlays" :key="i"
                class="absolute pointer-events-auto cursor-context-menu hover:bg-red-50 hover:bg-opacity-30 dark:hover:bg-red-900/50" :style="{
                  top: overlay.bounds.top + 'px',
                  left: overlay.bounds.left + 'px',
                  width: overlay.bounds.width + 'px',
                  height: overlay.bounds.height + 'px',
                  borderBottom: '2px dotted #ef4444'
                }" @contextmenu.prevent="openSpellMenu($event, overlay.match)"
                @click.stop="openSpellMenu($event, overlay.match)" title="Clic pour corriger"></div>
            </div>
          </div>
        </div>

        <!-- INSÉRER ICI VOTRE COMPOSANT AI Copilot -->
        <AiCopilot v-if="config?.llm && config?.llm.api_key && config?.llm.api_url && config?.llm.model" 
        layout="vertical" 
        @insert-text="handleAiInsertion" :email-context="form.body" :selection="editorSelection" />

      </div>

      <!-- MENU CONTEXTUEL DES SUGGESTIONS -->
      <Teleport to="body">
        <div v-if="spellMenu.show && spellMenu.match"
          class="fixed z-[100] w-64 bg-white border border-gray-200 rounded-md shadow-xl overflow-hidden dark:bg-zinc-900 dark:border-zinc-800" :style="{
            top: spellMenu.y + 'px', left: spellMenu.x + 'px',
            transform: `translate(${spellMenu.isLeftwards ? 'calc(-100% - 5px)' : '5px'}, ${spellMenu.isUpwards ? 'calc(-100% - 5px)' : '5px'})`
          }" @contextmenu.prevent @click.stop>
          <div class="px-3 py-2 bg-red-50 border-b border-red-100 text-xs font-semibold text-red-800 dark:bg-red-900/30 dark:border-red-800 dark:text-red-300">
            {{ spellMenu.match.message }}
          </div>

          <div class="max-h-48 overflow-y-auto">
            <button v-for="rep in spellMenu.match.replacements" :key="rep.value" @click="applyCorrection(rep.value)"
              class="w-full text-left px-4 py-2 text-sm text-gray-700 hover:bg-blue-50 hover:text-blue-700 transition-colors dark:text-zinc-300 dark:hover:bg-blue-900/50">
              {{ rep.value }}
            </button>

            <div v-if="spellMenu.match.replacements.length === 0" class="px-4 py-3 text-sm text-gray-500 italic dark:text-zinc-400">
              Aucune suggestion
            </div>
          </div>
        </div>
      </Teleport>

    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, reactive, watch, onMounted, onBeforeUnmount, onUnmounted, nextTick } from 'vue'
import { invoke } from '@tauri-apps/api/core' // Tauri v2
import { open, ask } from '@tauri-apps/plugin-dialog' // API native pour ouvrir l'explorateur de fichiers
import { defaultDialogDir } from '../utils/dialogDir'
import { sanitizeQuotedHtml } from '../utils/emailHtml'
import { draftsFolderOf } from '../utils/drafts'
import { emailOf } from '../utils/ownAddress'

import { useEditor, EditorContent, Extension, Node as TiptapNode, mergeAttributes, type JSONContent } from '@tiptap/vue-3'
import { isUnchangedSignature, normalizeDelimiter, signatureNode } from '../utils/signature'
import StarterKit from '@tiptap/starter-kit'
import Image from '@tiptap/extension-image'
import TextAlign from '@tiptap/extension-text-align'
import { TextStyle, Color } from '@tiptap/extension-text-style'
import Highlight from '@tiptap/extension-highlight'

import { AddressMatch, AppConfig, CopilotSelection, DraftState, ErrorOverlay, LTMatch, Message, MessageDto, ReplyMode } from '../types';
import AiCopilot from './AiCopilot.vue'

// Types
interface AttachmentUI {
  path: string
  name: string
  isPart: boolean
  /** Message entier joint en message/rfc822 (transfert en pièce jointe). */
  isMessage?: boolean
  messageId?: string
  part?: number

}

// Props
const props = defineProps<{
  messageId: string
  replyMode: ReplyMode
  tabsId: string,
  isHtml: boolean,
  message: MessageDto | null
  config: AppConfig | undefined
  /** Texte placé en tête de la réponse (réponse rapide IA). */
  initialText?: string
  /** Nouveau message pré-rempli (ex. lien mailto: de désinscription). */
  prefill?: { to: string; subject: string; body: string }
  /** Brouillon à rouvrir (replyMode « draft »). */
  draftId?: string
}>()

/** Mode et message d'origine : ceux des props, ou ceux du brouillon rouvert. */
const originMode = ref<ReplyMode>(props.replyMode === 'draft' ? 'new' : props.replyMode)
const originId = ref(props.replyMode === 'draft' ? '' : props.messageId)


// --- FORMAT DU MESSAGE (HTML ou texte brut) ---
// Un nouveau message reprend le dernier format choisi pour un nouveau message ;
// une réponse suit le format du message d'origine. Modifiable à tout moment.
const FORMAT_KEY = 'compose.format'
const storedFormat = (): 'html' | 'text' | null => {
  try {
    const v = localStorage.getItem(FORMAT_KEY)
    return v === 'html' || v === 'text' ? v : null
  } catch {
    return null
  }
}
/** Transfert en pièce jointe : corps vide, le message d'origine part en .eml. */
const forwardAsAttachment = props.replyMode === 'forward-attachment'
const htmlMode = ref(props.replyMode === 'new' || forwardAsAttachment ? storedFormat() !== 'text' : props.isHtml)

const emit = defineEmits<{
  (e: 'close', id: string): void
  (e: 'sent', id: string): void
  /** Nouvelle version du brouillon (Message-ID). */
  (e: 'draft-saved', tabId: string, draftId: string): void
}>()
const isSearching = ref<Record<string, boolean>>({ to: false, cc: false, bcc: false });
const recipients = ref<Record<string, AddressMatch[]>>({ to: [], cc: [], bcc: [] });
const queries = ref<Record<string, string>>({ to: '', cc: '', bcc: '' });
const suggestions = ref<Record<string, AddressMatch[]>>({ to: [], cc: [], bcc: [] });
const highlightedIndex = ref<Record<string, number>>({ to: -1, cc: -1, bcc: -1 });
const containerRefs = ref<Record<string, HTMLElement | null>>({});



function setContainerRef(el: any, field: string) {
  if (el) containerRefs.value[field] = el;
}

function getDropdownStyle() {
  return { top: '100%', left: '0px', zIndex: '1000' };
}

type RecipientField = 'to' | 'cc' | 'bcc'
const MIN_QUERY_LENGTH = 2
// Une minuterie par champ : taper dans « Cc » n'annule plus la recherche de « À ».
const debounceTimers: Partial<Record<RecipientField, ReturnType<typeof setTimeout>>> = {}

async function onInputChanged(field: RecipientField) {
  const q = queries.value[field].trim()
  clearTimeout(debounceTimers[field])
  if (q.length < MIN_QUERY_LENGTH) {
    suggestions.value[field] = []
    isSearching.value[field] = false
    return
  }
  isSearching.value[field] = true
  debounceTimers[field] = setTimeout(async () => {
    try {
      const results = await invoke<AddressMatch[]>('lookup_address', { query: q, limit: 20 })
      if (queries.value[field].trim() === q) {
        suggestions.value[field] = results
        highlightedIndex.value[field] = 0
      }
    } catch (e) {
      console.error('Recherche d\'adresses impossible :', e)
      if (queries.value[field].trim() === q) suggestions.value[field] = []
    } finally {
      if (queries.value[field].trim() === q) isSearching.value[field] = false
    }
  }, 150)
}

// Le champ envoyé (form.to / cc / bcc) suit toujours les pastilles affichées.
function syncForm(field: RecipientField) {
  form[field] = recipients.value[field].map(r => r.email).join(',')
}

/** « Nom <a@b> », « <a@b> » ou « a@b » ; null si ce n'est pas une adresse. */
function parseAddress(raw: string): AddressMatch | null {
  const text = raw.trim()
  const angle = text.match(/^(.*)<([^<>\s]+@[^<>\s]+)>$/)
  if (angle) {
    const name = angle[1].trim().replace(/^"|"$/g, '')
    return { name: name || angle[2], email: angle[2] }
  }
  return /^[^\s@<>,;]+@[^\s@<>,;]+$/.test(text) ? { name: text, email: text } : null
}

function selectAddress(field: RecipientField, addr: AddressMatch) {
  if (!addr.email.includes('@')) {
    console.error('Adresse invalide :', addr.email)
    return
  }
  if (!recipients.value[field].some(r => r.email.toLowerCase() === addr.email.toLowerCase())) {
    recipients.value[field].push(addr)
  }
  queries.value[field] = ''
  suggestions.value[field] = []
  isSearching.value[field] = false
  clearTimeout(debounceTimers[field])
  syncForm(field)
}

function removeRecipient(field: RecipientField, email: string) {
  recipients.value[field] = recipients.value[field].filter(a => a.email !== email)
  syncForm(field)
}

/** Virgule ou point-virgule : valide l'adresse en cours de saisie. */
function onSeparatorKey(field: RecipientField, event: KeyboardEvent) {
  if (event.key !== ',' && event.key !== ';') return
  event.preventDefault()
  completeAddress(field)
}

/** Collage de plusieurs adresses (séparées par virgule, point-virgule ou retour à la ligne). */
function onPasteAddresses(field: RecipientField, event: ClipboardEvent) {
  const text = event.clipboardData?.getData('text') ?? ''
  const parts = text.split(/[,;\n]+/).map(p => p.trim()).filter(Boolean)
  const parsed = parts.map(parseAddress)
  if (parts.length < 2 && !parsed[0]) return // collage simple : comportement normal
  event.preventDefault()
  parsed.forEach(a => a && selectAddress(field, a))
  const invalid = parts.filter((_, i) => !parsed[i])
  queries.value[field] = invalid.join(', ')
}

/** En quittant le champ, une adresse complète tapée n'est pas perdue. */
function onRecipientBlur(field: RecipientField) {
  setTimeout(() => {
    const addr = parseAddress(queries.value[field])
    if (addr) selectAddress(field, addr)
    suggestions.value[field] = []
  }, 150) // laisse passer le clic sur une suggestion
}

function highlightNext(field: 'to' | 'cc' | 'bcc') {
  if (suggestions.value[field].length > 0) {
    highlightedIndex.value[field] = (highlightedIndex.value[field] + 1) % suggestions.value[field].length;
  }
}

function highlightPrev(field: 'to' | 'cc' | 'bcc') {
  if (suggestions.value[field].length > 0) {
    highlightedIndex.value[field] = (highlightedIndex.value[field] - 1 + suggestions.value[field].length) % suggestions.value[field].length;
  }
}

function completeAddress(field: RecipientField) {
  const query = queries.value[field].trim()
  if (!query) return

  // 1. Une suggestion est surlignée : on la prend
  const selected = suggestions.value[field][highlightedIndex.value[field]]
  if (selected) {
    selectAddress(field, selected)
    return
  }

  // 2. Sinon, la saisie elle-même si c'est une adresse
  const addr = parseAddress(query)
  if (addr) selectAddress(field, addr)
}

// État de l'interface
const isLoading = ref(true)
const isSending = ref(false)
const showBcc = ref(false)
const attachments = ref<AttachmentUI[]>([])
const errorMsg = ref('');
const successMsg = ref('');


// Gestion des comptes

const accounts = ref(props.config?.accounts)

const form = reactive({
  account: accounts.value ? accounts.value[0]?.id || '' : '',
  to: '',
  cc: '',
  bcc: '',
  subject: '',
  body: ''
})


const editorSelection = ref<CopilotSelection | null>(null)

/** `In-Reply-To` / `References` de la réponse, fournis par `notmuch reply`. */
const threadHeaders = { inReplyTo: '', references: '' }

// --- BARRE D'OUTILS : constantes ---
const tbClass = (active: boolean) => [
  'inline-flex items-center justify-center gap-0.5 min-w-8 h-8 px-1.5 rounded text-sm text-gray-700 hover:bg-gray-200',
  'disabled:opacity-40 disabled:hover:bg-transparent dark:text-zinc-300 dark:hover:bg-zinc-700',
  active ? 'bg-gray-200 dark:bg-zinc-700' : '',
]
const TEXT_COLORS = [
  { label: 'Noir', value: '#111827' },
  { label: 'Gris', value: '#6b7280' },
  { label: 'Rouge', value: '#dc2626' },
  { label: 'Orange', value: '#ea580c' },
  { label: 'Vert', value: '#16a34a' },
  { label: 'Bleu', value: '#2563eb' },
  { label: 'Violet', value: '#7c3aed' },
]
const HIGHLIGHT_COLOR = '#fef08a'
const ALIGNMENTS = [
  { value: 'left', label: 'Aligner à gauche', path: 'M4 6h16M4 12h10M4 18h14' },
  { value: 'center', label: 'Centrer', path: 'M4 6h16M7 12h10M5 18h14' },
  { value: 'right', label: 'Aligner à droite', path: 'M4 6h16M10 12h10M6 18h14' },
]

// --- IMAGES INLINE ---
// Les octets restent ici ; l'éditeur n'affiche qu'une URL blob: et l'identifiant.
// Le HTML (form.body, copilote, historique) ne contient donc jamais de base64.
// À l'envoi, chaque image devient une partie `cid:` d'un multipart/related.
const INLINE_IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']
const MAX_INLINE_IMAGE_BYTES = 5 * 1024 * 1024
const MAX_INLINE_TOTAL_BYTES = 20 * 1024 * 1024
interface InlineImage { blob: Blob, url: string, name: string, cid: string }
const inlineImages = new Map<string, InlineImage>()
const imageError = ref('')
const imageInput = ref<HTMLInputElement | null>(null)

/**
 * N'accepte que les images insérées dans cette fenêtre (`data-inline-id` connu) :
 * les images distantes d'un message cité ou d'un collage HTML sont ignorées,
 * donc jamais chargées (pas de pixel de suivi) ni renvoyées.
 */
const InlineImageNode = Image.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      inlineId: {
        default: null,
        parseHTML: (el: HTMLElement) => el.getAttribute('data-inline-id'),
        renderHTML: (attrs: { inlineId?: string | null }) => attrs.inlineId ? { 'data-inline-id': attrs.inlineId } : {},
      },
    }
  },
  parseHTML() {
    return [{
      tag: 'img[data-inline-id]',
      getAttrs: (el: HTMLElement) => {
        const img = inlineImages.get(el.getAttribute('data-inline-id') || '')
        return img ? { src: img.url, inlineId: el.getAttribute('data-inline-id'), alt: img.name } : false
      },
    }]
  },
}).configure({ inline: true, allowBase64: false })

/** Bloc signature (`<div data-signature>`), retrouvé au changement de compte. */
const SignatureNode = TiptapNode.create({
  name: 'signature',
  group: 'block',
  content: 'block+',
  defining: true,
  parseHTML: () => [{ tag: 'div[data-signature]' }],
  renderHTML: ({ HTMLAttributes }) => ['div', mergeAttributes(HTMLAttributes, { 'data-signature': '', class: 'signature' }), 0],
})

const LinkShortcut = Extension.create({
  name: 'linkShortcut',
  addKeyboardShortcuts() {
    return {
      'Mod-k': () => {
        if (htmlMode.value) openLinkPopover()
        return htmlMode.value
      },
    }
  },
})

/** Raison du refus d'une image (format, taille, total du message), ou null. */
const refuseInlineImage = (type: string, size: number, name: string): string | null => {
  if (!INLINE_IMAGE_TYPES.includes(type.toLowerCase())) {
    return `Format d'image non pris en charge : ${name || type} (PNG, JPEG, GIF ou WebP).`
  }
  if (size > MAX_INLINE_IMAGE_BYTES) return `Image trop volumineuse : ${name || 'image'} (5 Mo maximum).`
  let total = size
  inlineImages.forEach(img => { total += img.blob.size })
  if (total > MAX_INLINE_TOTAL_BYTES) return `Images trop volumineuses : 20 Mo maximum au total (${name || 'image'}).`
  return null
}

const registerInlineImage = (blob: Blob, fileName: string) => {
  const id = crypto.randomUUID()
  const name = fileName || `image.${blob.type.split('/')[1] || 'png'}`
  const img = { blob, url: URL.createObjectURL(blob), name, cid: `img-${id}@notmuchtauri` }
  inlineImages.set(id, img)
  return { id, ...img }
}

/** Content-ID comparable : sans chevrons, décodé (RFC 2392), en minuscules. */
const normalizeCid = (cid: string): string => {
  let value = cid.trim().replace(/^<|>$/g, '')
  try {
    value = decodeURIComponent(value)
  } catch {
    // CID mal encodé : comparé tel quel.
  }
  return value.toLowerCase()
}

/**
 * Reprend dans le HTML cité (réponse, transfert, modifier) les images `cid:` du
 * message d'origine : leurs octets sont lus dans la partie MIME correspondante et
 * enregistrés comme des images inline de ce brouillon (nouveau CID à l'envoi).
 * Les images distantes et les `cid:` sans partie restent ignorés par l'éditeur.
 */
const adoptQuotedImages = async (html: string, message: MessageDto | null): Promise<string> => {
  const parts = (message?.inlineImages ?? []).filter(p => p.contentId)
  if (!message || !parts.length || !/cid:/i.test(html)) return html
  const byCid = new Map(parts.map(p => [normalizeCid(p.contentId!), p]))
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html')
  const adopted = new Map<number, { id: string, url: string, name: string } | null>()
  for (const imgEl of doc.querySelectorAll('img')) {
    const src = imgEl.getAttribute('src') || ''
    const part = /^cid:/i.test(src) ? byCid.get(normalizeCid(src.slice(4))) : undefined
    if (!part) continue
    if (!adopted.has(part.partId)) {
      let img: { id: string, url: string, name: string } | null = null
      try {
        if (INLINE_IMAGE_TYPES.includes(part.contentType.toLowerCase())) {
          const bytes = await invoke<ArrayBuffer>('get_message_part_bytes', { messageId: message.id, partId: part.partId })
          if (!refuseInlineImage(part.contentType, bytes.byteLength, part.filename)) {
            img = registerInlineImage(new Blob([bytes], { type: part.contentType.toLowerCase() }), part.filename)
          }
        }
      } catch (error) {
        console.error(`Image citée illisible (partie ${part.partId})`, error)
      }
      adopted.set(part.partId, img)
    }
    const img = adopted.get(part.partId)
    if (!img) continue
    imgEl.setAttribute('src', img.url)
    imgEl.setAttribute('data-inline-id', img.id)
    if (!imgEl.getAttribute('alt')) imgEl.setAttribute('alt', img.name)
  }
  const skipped = [...adopted.values()].filter(v => !v).length
  if (skipped) {
    imageError.value = skipped === 1
      ? '1 image du message d\'origine n\'a pas été reprise (format ou taille).'
      : `${skipped} images du message d'origine n'ont pas été reprises (format ou taille).`
  }
  return doc.body.innerHTML
}

const addInlineImages = (files: File[], pos?: number): boolean => {
  if (!htmlMode.value || !editor.value) return false
  const images = files.filter(f => f.type.startsWith('image/'))
  if (!images.length) return false
  imageError.value = ''
  const nodes = []
  for (const file of images) {
    const refused = refuseInlineImage(file.type, file.size, file.name)
    if (refused) {
      imageError.value = refused
      continue
    }
    const img = registerInlineImage(file, file.name)
    nodes.push({ type: 'image', attrs: { src: img.url, alt: img.name, inlineId: img.id } })
  }
  if (nodes.length) {
    const chain = editor.value.chain().focus()
    if (pos !== undefined) chain.insertContentAt(pos, nodes).run()
    else chain.insertContent(nodes).run()
  }
  return true
}

const onImageInput = (event: Event) => {
  const input = event.target as HTMLInputElement
  addInlineImages([...(input.files ?? [])])
  input.value = ''
}

const blobToBase64 = (blob: Blob): Promise<string> => new Promise((resolve, reject) => {
  const reader = new FileReader()
  reader.onload = () => resolve(String(reader.result).replace(/^data:[^,]*,/, ''))
  reader.onerror = () => reject(reader.error)
  reader.readAsDataURL(blob)
})

// --- COULEUR, LIENS, EFFACEMENT ---
const colorMenuOpen = ref(false)
const applyColor = (color: string | null) => {
  const chain = editor.value?.chain().focus()
  if (color) chain?.setColor(color).run()
  else chain?.unsetColor().run()
  colorMenuOpen.value = false
}

const clearFormatting = () => {
  editor.value?.chain().focus().unsetAllMarks().clearNodes().unsetTextAlign().run()
}

const linkPopover = reactive({ show: false, url: '', editing: false, error: '' })
const linkInput = ref<HTMLInputElement | null>(null)

const openLinkPopover = () => {
  if (!editor.value) return
  colorMenuOpen.value = false
  const href = editor.value.getAttributes('link').href as string | undefined
  Object.assign(linkPopover, { show: true, url: href ?? '', editing: !!href, error: '' })
  nextTick(() => linkInput.value?.select())
}

const closeLinkPopover = (refocus = false) => {
  linkPopover.show = false
  if (refocus) editor.value?.commands.focus()
}

/** Complète l'adresse saisie (schéma, mailto:) ; null si elle n'est pas acceptable. */
const normalizeLink = (raw: string): string | null => {
  const url = raw.trim()
  if (/^[^\s@/:]+@[^\s@/]+\.[^\s@/]+$/.test(url)) return `mailto:${url}`
  const withScheme = /^[a-z][a-z0-9+.-]*:/i.test(url) ? url : `https://${url}`
  try {
    const parsed = new URL(withScheme)
    if (!['http:', 'https:', 'mailto:'].includes(parsed.protocol)) return null
    if (parsed.protocol !== 'mailto:' && !parsed.hostname) return null
    return withScheme
  } catch {
    return null
  }
}

const applyLink = () => {
  if (!editor.value) return
  if (!linkPopover.url.trim()) return removeLink()
  const href = normalizeLink(linkPopover.url)
  if (!href) {
    linkPopover.error = 'Adresse invalide : http(s) ou e-mail uniquement.'
    return
  }
  const { empty } = editor.value.state.selection
  const chain = editor.value.chain().focus()
  if (empty && !editor.value.isActive('link')) {
    // Pas de sélection : l'adresse devient le texte du lien.
    const text = href.replace(/^mailto:/, '')
    chain.insertContent({ type: 'text', text, marks: [{ type: 'link', attrs: { href } }] }).run()
  } else {
    chain.extendMarkRange('link').setLink({ href }).run()
  }
  closeLinkPopover()
}

const removeLink = () => {
  editor.value?.chain().focus().extendMarkRange('link').unsetLink().run()
  closeLinkPopover()
}

/**
 * Texte brut d'un HTML d'éditeur : une ligne par paragraphe (comme le mode texte),
 * listes en « - » / « 1. », citations préfixées par « > », liens « texte <url> ».
 */
const htmlToPlainLines = (html: string): string[] => {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html')
  const inline = (node: Node): string => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? ''
    if (!(node instanceof HTMLElement)) return ''
    if (node.tagName === 'BR') return '\n'
    if (node.tagName === 'IMG') return node.getAttribute('alt') ? `[${node.getAttribute('alt')}]` : ''
    const inner = [...node.childNodes].map(inline).join('')
    if (node.tagName === 'A') {
      const target = (node.getAttribute('href') ?? '').replace(/^mailto:/i, '')
      if (!target || inner.trim() === target) return inner || target
      return inner.trim() ? `${inner} <${target}>` : target
    }
    return inner
  }
  const blocks = (parent: Element): string[] => {
    const lines: string[] = []
    let pending = ''
    const flush = () => {
      if (pending) lines.push(...pending.split('\n'))
      pending = ''
    }
    for (const child of parent.childNodes) {
      const tag = child instanceof HTMLElement ? child.tagName : ''
      if (tag === 'UL' || tag === 'OL') {
        flush()
        let n = 1
        for (const li of (child as HTMLElement).children) {
          const marker = tag === 'OL' ? `${n++}. ` : '- '
          const inner = blocks(li)
          inner.forEach((line, i) => lines.push((i === 0 ? marker : ' '.repeat(marker.length)) + line))
        }
      } else if (tag === 'BLOCKQUOTE') {
        flush()
        lines.push(...blocks(child as HTMLElement).map(line => (line ? `> ${line}` : '>')))
      } else if (/^(P|H[1-6]|DIV|LI|PRE)$/.test(tag)) {
        flush()
        lines.push(...blocks(child as HTMLElement))
        if (!(child as HTMLElement).childNodes.length) lines.push('')
      } else if (tag === 'HR') {
        flush()
        lines.push('---')
      } else {
        pending += inline(child)
      }
    }
    flush()
    return lines
  }
  return blocks(doc.body)
}

const plainLinesToHtml = (lines: string[]): string =>
  lines.map(line => (line ? `<p>${escapeHtml(line)}</p>` : '<p></p>')).join('')

/** Vrai si passer en texte brut perd quelque chose (mise en forme, images, structure). */
const hasRichContent = (): boolean => {
  let rich = false
  editor.value?.state.doc.descendants(node => {
    if (rich) return false
    if (!['doc', 'paragraph', 'text', 'hardBreak', 'signature'].includes(node.type.name)) rich = true
    else if (node.attrs.textAlign) rich = true
    else if (node.marks.some(m => m.type.name !== 'link')) rich = true
    return !rich
  })
  return rich
}

/** Passage en texte : chaque partie devient des lignes, le bloc signature reste un bloc. */
const plainKeepingSignature = (html: string): string => {
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html')
  let out = ''
  let pending = ''
  const flush = () => {
    if (pending) out += plainLinesToHtml(htmlToPlainLines(pending))
    pending = ''
  }
  for (const child of [...doc.body.childNodes]) {
    if (child instanceof HTMLElement && child.matches('div[data-signature]')) {
      flush()
      out += `<div data-signature>${plainLinesToHtml(htmlToPlainLines(child.innerHTML))}</div>`
    } else {
      pending += child instanceof HTMLElement ? child.outerHTML : escapeHtml(child.textContent ?? '')
    }
  }
  flush()
  return out
}

/** HTML laissé en passant en texte : restauré tel quel si le texte n'a pas changé. */
let htmlSnapshot: { html: string, text: string } | null = null

const setFormat = async (html: boolean) => {
  if (!editor.value || html === htmlMode.value) return
  if (props.replyMode === 'new' || forwardAsAttachment) {
    try { localStorage.setItem(FORMAT_KEY, html ? 'html' : 'text') } catch { /* stockage indisponible */ }
  }
  closeToolbarMenus()
  spellingMatches.value = []
  errorOverlays.value = []
  if (html) {
    htmlMode.value = true
    if (htmlSnapshot && htmlSnapshot.text === form.body) editor.value.commands.setContent(htmlSnapshot.html)
    htmlSnapshot = null
    form.body = editor.value.getHTML()
    return
  }
  if (hasRichContent()) {
    const ok = await ask('La mise en forme et les images seront perdues en texte brut. Continuer ?', {
      title: 'Passer en texte brut', kind: 'warning', okLabel: 'Passer en texte', cancelLabel: 'Annuler',
    })
    if (!ok) return
  }
  const previous = editor.value.getHTML()
  htmlMode.value = false
  editor.value.commands.setContent(plainKeepingSignature(previous))
  form.body = editor.value.getText({ blockSeparator: '\n' })
  htmlSnapshot = { html: previous, text: form.body }
}

const closeToolbarMenus = () => {
  colorMenuOpen.value = false
  linkPopover.show = false
}

// --- 1. INITIALISATION DE TIPTAP ---
const editor = useEditor({
  extensions: [StarterKit.configure({
    heading: {
      levels: [1, 2, 3],
    },
    link: {
      openOnClick: false,
      autolink: true,
      defaultProtocol: 'https',
      protocols: ['mailto'],
      isAllowedUri: (url, ctx) => ctx.defaultValidate(url) && /^(https?:|mailto:)/i.test(url),
      HTMLAttributes: { target: '_blank', rel: 'noopener noreferrer' },
    },
  }),
  InlineImageNode,
  SignatureNode,
  TextStyle,
  Color,
  Highlight.configure({ multicolor: true }),
  TextAlign.configure({ types: ['heading', 'paragraph'], alignments: ['left', 'center', 'right'] }),
  LinkShortcut,
  ],
  content: form.body,
  // Sélection courante, proposée au copilote comme contexte (conservée quand l'éditeur perd le focus).
  onSelectionUpdate: ({ editor }) => {
    const { from, to, empty } = editor.state.selection
    const text = empty ? '' : editor.state.doc.textBetween(from, to, '\n')
    editorSelection.value = text.trim() ? { text, target: { from, to } } : null
  },
  onUpdate: ({ editor }) => {
    // Synchronisation avec la variable form.body
    form.body = htmlMode.value ? editor.getHTML() : editor.getText({ blockSeparator: '\n' })

    // Si l'utilisateur tape du texte, on efface les erreurs pour éviter les décalages
    if (spellingMatches.value.length > 0) {
      spellingMatches.value = []
      errorOverlays.value = []
    }
  },
  // Recalcule les soulignements lors du défilement interne de l'éditeur
  editorProps: {
    attributes: {
      class: 'prose-sm sm:prose-base lg:prose-lg xl:prose-2xl w-full',
    },
    // Images collées ou déposées : insérées inline (cid:) au lieu d'être perdues.
    handlePaste: (_view, event) => addInlineImages([...(event.clipboardData?.files ?? [])]),
    handleDrop: (view, event, _slice, moved) => {
      if (moved) return false
      const files = [...(event.dataTransfer?.files ?? [])]
      if (!files.some(f => f.type.startsWith('image/'))) return false
      const pos = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos
      event.preventDefault()
      return addInlineImages(files, pos)
    },
    handleScrollToSelection: () => {
      updateOverlays()
      return false
    }
  }
})

const init = async () => {

  document.addEventListener('click', closeSpellMenu)
  document.addEventListener('click', closeToolbarMenus)
  // On écoute le scroll de l'éditeur Tiptap
  if (editor.value?.view.dom) {
    editor.value.view.dom.addEventListener('scroll', updateOverlays)
  }
  if (props.config){

    const defaultAccount = props.config.accounts.find(a => a.is_default);
    form.account = defaultAccount ? defaultAccount.id : '';
  }

  if (props.replyMode === 'draft') {
    await restoreDraft()
  } else if (props.replyMode == 'editasnew') {
    isLoading.value = true


    form.to = props.message?.to || ''
    let mails = splitEmails(props.message!.to);
    mails.forEach(m => {
      recipients.value['to'].push({
        name: m,
        email: m
      })

    })
    form.cc = props.message?.cc || ''
    mails = splitEmails(props.message!.cc);
    mails.forEach(m => {
      recipients.value['cc'].push({
        name: m,
        email: m
      })
    })


    form.subject = props.message?.subject || ''
    if (!htmlMode.value) {
      form.body = props.message?.textBody ?? ''
      editor.value?.commands.setContent(plainLinesToHtml(form.body.split('\n')))
    } else {
      form.body = await adoptQuotedImages(sanitizeQuotedHtml(props.message?.htmlBody || ''), props.message)
      if (editor.value) {
        editor.value.commands.setContent(form.body)
      }

    }
    if (props.message?.attachments) {
      for (const a of props.message?.attachments!) {
        attachments.value.push({
          path: a.filename,
          name: a.filename,
          part: a.partId,
          messageId: props.message.id,
          isPart: true
        })
      }
    }


    isLoading.value = false


  } else {
    try {
      isLoading.value = true
      if (props.messageId !== '') {
        let mess: Message = {
          id: "-1",
          subject: '',
          from: '',
          to: '',
          date: '',
          body: '',
          tags: [],
          is_read: false,
          has_attachments: false
        }
        if (props.message !== null && htmlMode.value) {
          mess = {
            id: props.message.id,
            subject: props.message.subject,
            from: props.message.from,
            to: props.message.to,
            date: props.message.date,
            body: props.message.htmlBody!,
            tags: [],
            is_read: false,
            has_attachments: false
          }
        }
        const replyData: any = await invoke('get_reply_data', {
          messageId: props.messageId,
          // Sujet « Fwd: » et References comme un transfert intégré.
          replyMode: forwardAsAttachment ? 'forward' : props.replyMode,
          message: mess
        })



        form.to = replyData.to || ''
    let mails = splitEmails(replyData.to);
    mails.forEach(m => {
      recipients.value['to'].push({
        name: m,
        email: m
      })
    })
        form.cc = replyData.cc || ''
            mails = splitEmails(replyData.cc);
    mails.forEach(m => {
      recipients.value['cc'].push({
        name: m,
        email: m
      })
    })

        form.subject = replyData.subject || ''
        // En-têtes de fil : la réponse rejoint la conversation ; un transfert
        // n'a que References (rangé localement dans le fil d'origine).
        if (['reply', 'reply-all', 'forward', 'forward-attachment'].includes(props.replyMode)) {
          threadHeaders.inReplyTo = props.replyMode === 'reply' || props.replyMode === 'reply-all' ? replyData.inReplyTo || '' : ''
          threadHeaders.references = replyData.references || ''
        }
        const lead = props.initialText?.trim() ?? ''
        if (forwardAsAttachment) {
          // Rien à citer : le message d'origine est joint tel quel.
          form.body = ''
          editor.value?.commands.setContent('<p></p>')
          const name = `${(props.message?.subject || 'message').trim() || 'message'}.eml`
          attachments.value.push({ path: name, name, isPart: false, isMessage: true, messageId: props.messageId })
        } else if (!htmlMode.value) {
          leadBlocks = lead.split('\n').length
          form.body = `${lead}\n${replyData.body}`
          editor.value?.commands.setContent(plainLinesToHtml(form.body.split('\n')))
        } else {
          const leadHtml = lead
            ? lead.split(/\n{2,}/).map(p => `<p>${escapeHtml(p).replace(/\n/g, '<br>')}</p>`).join('')
            : '<p></p>'
          leadBlocks = lead ? lead.split(/\n{2,}/).length : 1
          form.body = leadHtml + await adoptQuotedImages(sanitizeQuotedHtml(replyData.bodyhtml), props.message)
          if (editor.value) {
            editor.value.commands.setContent(form.body)
          }

        }

        if (props.replyMode==='forward'){
        if (props.message?.attachments) {
          for (const a of props.message?.attachments!) {
            attachments.value.push({
              path: a.filename,
              name: a.filename,
              part: a.partId,
              messageId: props.message.id,
              isPart: true
            })
          }
        }

        }

      } else {
        form.to = ''
        form.cc = ''
        form.subject = ''
        form.body = `\n\n${''}`

      }

    } catch (error) {
      console.error("Erreur lors de la préparation de la réponse:", error)
    } finally {
      isLoading.value = false
    }
  }

}


onMounted(async () => {
  await init();
  applyPrefill();
  addInitialSignature()
  await nextTick()
  // Le message tel qu'ouvert n'est pas un brouillon : seule une modification l'est.
  lastSaved = snapshot()
  ready = true
})

function applyPrefill() {
  const p = props.prefill
  if (!p || props.replyMode !== 'new') return
  const address = parseAddress(p.to)
  if (address) {
    recipients.value.to = [address]
    syncForm('to')
  }
  form.subject = p.subject
  if (p.body.trim()) {
    const html = p.body.split(/\n{2,}/).map(par => `<p>${escapeHtml(par).replace(/\n/g, '<br>')}</p>`).join('')
    form.body = html
    editor.value?.commands.setContent(html)
  }
}

// --- GESTION DES PIÈCES JOINTES ---

const addAttachments = async () => {
  try {
    // Ouvre la fenêtre système native de sélection de fichiers
    const selected = await open({
      multiple: true,
      defaultPath: (await defaultDialogDir()) ?? undefined,
      title: 'Sélectionnez des pièces jointes',
    })

    if (!selected) return // L'utilisateur a annulé

    // Tauri retourne soit un tableau (multiple: true), soit un string
    const paths = Array.isArray(selected) ? selected : [selected]

    for (const filePath of paths) {
      // Éviter les doublons de fichiers
      if (!attachments.value.find(a => a.path === filePath)) {
        // Extraire le nom du fichier depuis le chemin absolu (compatible Windows \ et Unix /)
        const fileName = filePath.split(/[/\\]/).pop() || filePath
        attachments.value.push({
          path: filePath,
          name: fileName,
          isPart: false
        })
      }
    }
  } catch (error) {
    console.error("Erreur lors de la sélection des pièces jointes:", error)
  }
}

/**
 * Updates the editor content using the Quill API
 * @param text The text to set in the editor
 */


const removeAttachment = (index: number) => {
  attachments.value.splice(index, 1)
}

// --- ENVOI DU MAIL ---

const escapeHtml = (text: string): string =>
  text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

const splitEmails = (emailsStr: string): string[] => {
  return emailsStr
    .split(',')
    .map(e => e.trim())
    .filter(e => e.length > 0)
}

/**
 * Analyse le HTML généré par Tiptap et injecte les styles inline
 * obligatoires pour les clients mail (ex: blockquote).
 */
const prepareHtmlForSending = (rawHtml: string): { html: string, images: InlineImage[] } => {
  if (!rawHtml) return { html: '', images: [] };

  // 1. On transforme le texte HTML en un véritable arbre DOM en mémoire
  const parser = new DOMParser();
  const doc = parser.parseFromString(rawHtml, 'text/html');

  // 2. Le style exact que vous souhaitez appliquer
  const blockquoteStyle = "border-left:2px solid #1010ff;margin-left:5px;padding-left:5px;color:#000;font-weight:normal;font-style:normal;text-decoration:none;font-family:Helvetica,Arial,sans-serif;font-size:12pt;";

  // 3. On trouve tous les <blockquote> et on applique le style
  const blockquotes = doc.querySelectorAll('blockquote');
  blockquotes.forEach(bq => {
    // Si la balise avait déjà un style, on le conserve et on concatène le nouveau
    const currentStyle = bq.getAttribute('style') || '';
    const separator = currentStyle && !currentStyle.trim().endsWith(';') ? ';' : '';
    
    bq.setAttribute('style', `${currentStyle}${separator}${blockquoteStyle}`);
  });

  // Surlignage : couleur inline (certains clients ignorent <mark>).
  doc.querySelectorAll<HTMLElement>('mark').forEach(mark => {
    if (!mark.style.backgroundColor) mark.style.backgroundColor = HIGHLIGHT_COLOR
  });

  // Images inline : blob: → cid:, avec les octets à joindre.
  const images: InlineImage[] = [];
  doc.querySelectorAll('img').forEach(imgEl => {
    const img = inlineImages.get(imgEl.getAttribute('data-inline-id') || '');
    if (!img) {
      imgEl.remove();
      return;
    }
    imgEl.setAttribute('src', `cid:${img.cid}`);
    imgEl.removeAttribute('data-inline-id');
    if (!imgEl.getAttribute('alt')) imgEl.setAttribute('alt', img.name);
    (imgEl as HTMLElement).style.maxWidth = '100%';
    if (!imgEl.getAttribute('height')) (imgEl as HTMLElement).style.height = 'auto';
    if (!images.includes(img)) images.push(img);
  });

  // 4. On retourne le HTML propre et modifié
  return { html: doc.body.innerHTML, images };
}

/**
 * Message à envoyer (ou à enregistrer comme brouillon). Le HTML et ses images
 * sont lus avant tout await : l'appel reste valable pendant la fermeture.
 */
const buildPayload = async () => {
    const selectedAccount = accounts.value?.find(a => a.id === form.account)
    const fromAddress = selectedAccount?.email || ''

    // Mappage de notre tableau d'interface vers l'objet Rust attendu
    const attachmentPayload = attachments.value.map(file => ({
      path: file.path,
      isPart: file.isPart,
      partId: file.isPart ? file.part : -1,
      messageId: file.isPart || file.isMessage ? file.messageId : '',
      isMessage: !!file.isMessage,
      // On passe null (ou undefined) car le backend Rust a "Option<String>"
      // Optionnel: On pourrait utiliser un package NPM "mime-types" côté JS, 
      // ou laisser le Backend Rust deviner le mimetype (recommandé).
      mimeType: null
    }))

    const prepared = htmlMode.value ? prepareHtmlForSending(form.body) : null
    const finalBody = prepared ? prepared.html : normalizeDelimiter(form.body)
    const inlineImagePayload: { cid: string, mimeType: string, fileName: string, data: string }[] =
      await Promise.all((prepared?.images ?? []).map(async img => ({
        cid: img.cid,
        mimeType: img.blob.type,
        fileName: img.name,
        data: await blobToBase64(img.blob),
      })))

    const payload = {
      inReplyTo: threadHeaders.inReplyTo || null,
      references: threadHeaders.references || null,
      // Message d'origine marqué « répondu » / « transféré » une fois parti.
      markOriginal: originId.value && ['reply', 'reply-all', 'forward', 'forward-attachment'].includes(originMode.value)
        ? { messageId: originId.value, tag: originMode.value === 'reply' || originMode.value === 'reply-all' ? 'replied' : 'passed' }
        : null,
      from: fromAddress,
      to: splitEmails(form.to),
      cc: splitEmails(form.cc),
      bcc: splitEmails(form.bcc),
      subject: form.subject,
      body: finalBody,
      isHtml: htmlMode.value,
      attachments: attachmentPayload,
      inlineImages: inlineImagePayload,
      account: form.account,
      sentFolder: form.account ? accounts.value?.find(a => a.id === form.account)?.sent_folder || props.config?.default_sent_folder : props.config?.default_sent_folder
    }
    return payload
}

// Ctrl/Cmd+Entrée : envoyer, avec les mêmes conditions que le bouton Envoyer.
const sendFromKeyboard = () => {
  if (!isSending.value && form.to) sendEmail()
}

const sendEmail = async () => {
  try {
    isSending.value = true
    errorMsg.value = '';
    successMsg.value = '';

    const payload = await buildPayload()
    if (payload.to.length === 0) {
      errorMsg.value = "Veuillez spécifier au moins un destinataire.";
      isSending.value = false;
      return;
    }

    const outcome = await invoke<{ queued: boolean; reason: string | null }>('send_email', { payload })
    // Parti ou en boîte d'envoi : le brouillon n'a plus lieu d'être.
    sent = true
    cancelDraftTimer()
    if (draftId.value) {
      invoke('draft_delete', { id: draftId.value }).catch(e => console.error('Brouillon non supprimé :', e))
      draftId.value = ''
    }
    successMsg.value = outcome.queued
      ? `Serveur injoignable : message placé dans la boîte d'envoi, il partira automatiquement.${outcome.reason ? ` (${outcome.reason})` : ''}`
      : "Message envoyé avec succès !";
    emit('sent', props.tabsId)
    setTimeout(() => {
      close();
      // Reset du formulaire pour le prochain message
      form.to = ''; form.cc = ''; form.bcc = ''; form.subject = ''; form.body = '';
    }, outcome.queued ? 4000 : 1500);
  } catch (error) {
    console.error("Erreur lors de l'envoi de l'email:", error)
    errorMsg.value = `Erreur lors de l'envoi : ${error}`;

  } finally {
    isSending.value = false
  }
}

// --- SIGNATURE ---
// Ajoutée à l'ouverture d'un nouveau message, d'une réponse ou d'un transfert
// (pas d'un brouillon ni d'« Éditer comme nouveau », qui l'ont déjà) ;
// remplacée au changement de compte tant qu'elle n'a pas été modifiée.
/** Blocs de tête (texte de l'utilisateur) avant la citation d'une réponse. */
let leadBlocks: number | null = null
const signatureOf = (accountId: string) => accounts.value?.find(a => a.id === accountId)?.signature
const belowQuote = () => props.config?.signature_below_quote === true

/** Le bloc signature du message et sa position, s'il y en a un. */
function findSignature(): { pos: number, size: number, text: string } | null {
  let found: { pos: number, size: number, text: string } | null = null
  editor.value?.state.doc.forEach((node, offset) => {
    if (!found && node.type.name === 'signature') {
      found = { pos: offset, size: node.nodeSize, text: node.textBetween(0, node.content.size, '\n', '\n') }
    }
  })
  return found
}

/** Position d'une signature ajoutée : fin du message, ou juste avant la citation. */
function signaturePosition(): { pos: number, beforeQuote: boolean } {
  const doc = editor.value!.state.doc
  const atEnd = ['new', 'forward-attachment'].includes(originMode.value) || belowQuote()
  if (atEnd) {
    // Avant la ligne vide finale que l'éditeur garde toujours en bas.
    const last = doc.lastChild
    const pos = doc.childCount > 1 && last?.type.name === 'paragraph' && !last.content.size
      ? doc.content.size - last.nodeSize
      : doc.content.size
    return { pos, beforeQuote: false }
  }
  let blocks = leadBlocks
  if (blocks === null) {
    // Plus de repère d'ouverture : avant l'en-tête de citation ou la citation.
    blocks = doc.childCount
    doc.forEach((node, _offset, index) => {
      if (blocks !== doc.childCount) return
      if (node.type.name === 'blockquote') blocks = index
      else if (/a écrit|wrote|Message transféré|Forwarded message/i.test(node.textContent)) blocks = index
    })
  }
  let pos = 0
  doc.forEach((node, _offset, index) => { if (index < blocks!) pos += node.nodeSize })
  return { pos, beforeQuote: blocks < doc.childCount }
}

function insertSignature(signature: string | null | undefined) {
  const node = signatureNode(signature)
  if (!node || !editor.value) return
  const { pos, beforeQuote } = signaturePosition()
  // Avant la citation, une ligne vide la sépare de l'en-tête « … a écrit : ».
  const content: JSONContent[] = beforeQuote ? [node, { type: 'paragraph' }] : [node]
  editor.value.chain().insertContentAt(pos, content, { updateSelection: false }).run()
}

function addInitialSignature() {
  if (!['new', 'reply', 'reply-all', 'forward', 'forward-attachment'].includes(props.replyMode)) return
  if (!editor.value || findSignature()) return
  insertSignature(signatureOf(form.account))
  editor.value.commands.setTextSelection(1)
}

watch(() => form.account, (account, previous) => {
  if (!ready || !editor.value || account === previous) return
  const current = findSignature()
  if (current) {
    // Modifiée à la main : on n'y touche pas.
    if (!isUnchangedSignature(current.text, signatureOf(previous))) return
    const next = signatureNode(signatureOf(account))
    let to = current.pos + current.size
    if (!next) {
      // Retirée avant la citation : la ligne vide qui l'en séparait part aussi.
      const doc = editor.value.state.doc
      const after = doc.nodeAt(to)
      if (after?.type.name === 'paragraph' && !after.content.size && to + after.nodeSize < doc.content.size) to += after.nodeSize
    }
    const chain = editor.value.chain().deleteRange({ from: current.pos, to })
    if (next) chain.insertContentAt(current.pos, next, { updateSelection: false })
    chain.run()
  } else {
    leadBlocks = null
    insertSignature(signatureOf(account))
  }
})

const close = async () => {
  if (!sent && !discarded) await saveDraft()
  emit('close', props.tabsId)
}

// --- BROUILLONS ---
// Enregistrés dans le dossier Drafts du compte (notmuch insert), 5 s après la
// dernière modification, à la fermeture et quand l'onglet disparaît.
const DRAFT_DELAY_MS = 5000
const draftId = ref(props.replyMode === 'draft' ? props.draftId ?? '' : '')
const draftSavedAt = ref<Date | null>(null)
const draftSaving = ref(false)
const draftError = ref('')
let lastSaved = ''
let ready = false
let sent = false
let discarded = false
let draftTimer: ReturnType<typeof setTimeout> | null = null
let saving: Promise<void> | null = null

/** Ce qui fait un brouillon différent : comparé pour n'enregistrer que les changements. */
const snapshot = () => JSON.stringify([form.account, form.to, form.cc, form.bcc, form.subject, form.body, htmlMode.value,
  attachments.value.map(a => a.name)])

function isEmpty() {
  // La signature seule ne fait pas un message.
  let text = ''
  let hasImage = false
  editor.value?.state.doc.forEach(node => {
    if (node.type.name === 'signature') return
    text += node.textContent
    node.descendants(n => { if (n.type.name === 'image') hasImage = true })
  })
  return !form.to.trim() && !form.cc.trim() && !form.bcc.trim() && !form.subject.trim()
    && !text.trim() && !hasImage && !attachments.value.length
}

function draftState(): DraftState {
  return {
    account: form.account || null,
    isHtml: htmlMode.value,
    mode: originMode.value,
    originalId: originId.value || null,
    inReplyTo: threadHeaders.inReplyTo || null,
    references: threadHeaders.references || null,
    bcc: splitEmails(form.bcc),
    messageAttachments: attachments.value.filter(a => a.isMessage && a.messageId)
      .map(a => ({ messageId: a.messageId!, name: a.name })),
  }
}

function cancelDraftTimer() {
  if (draftTimer) clearTimeout(draftTimer)
  draftTimer = null
}

/** Enregistre le brouillon s'il a changé (une seule écriture à la fois). */
async function saveDraft(): Promise<void> {
  cancelDraftTimer()
  if (!ready || sent || discarded || isSending.value) return
  const snap = snapshot()
  if (snap === lastSaved || (isEmpty() && !draftId.value)) return
  // Lu tout de suite : l'onglet peut être en train de se fermer.
  const payloadPromise = buildPayload()
  const state = draftState()
  if (saving) await saving.catch(() => {})
  if (sent || discarded) return
  const account = accounts.value?.find(a => a.id === form.account)
  const previous = draftId.value
  saving = (async () => {
    draftSaving.value = true
    try {
      const saved = await invoke<{ id: string; message: MessageDto }>('draft_save', {
        payload: await payloadPromise,
        state,
        folder: draftsFolderOf(account, props.config?.default_sent_folder),
        previousId: previous || null,
      })
      // Les pièces jointes reprises de l'ancienne version pointent vers la nouvelle.
      if (previous) {
        const parts = [...saved.message.attachments]
        for (const a of attachments.value) {
          if (!a.isPart || a.messageId !== previous) continue
          const i = parts.findIndex(p => p.filename === a.name)
          if (i < 0) continue
          a.messageId = saved.id
          a.part = parts[i].partId
          parts.splice(i, 1)
        }
      }
      draftId.value = saved.id
      lastSaved = snap
      draftSavedAt.value = new Date()
      draftError.value = ''
      emit('draft-saved', props.tabsId, saved.id)
    } catch (e) {
      draftError.value = `Brouillon non enregistré : ${e}`
    } finally {
      draftSaving.value = false
    }
  })()
  const current = saving
  await current
  if (saving === current) saving = null
}

watch(snapshot, () => {
  if (!ready || sent || discarded) return
  cancelDraftTimer()
  draftTimer = setTimeout(() => { saveDraft() }, DRAFT_DELAY_MS)
})

/** « Supprimer le brouillon » : après confirmation, supprime et ferme. */
async function discardDraft() {
  const ok = await ask('Supprimer ce brouillon ? Il ne pourra pas être récupéré.', {
    title: 'Supprimer le brouillon', kind: 'warning', okLabel: 'Supprimer', cancelLabel: 'Annuler',
  })
  if (!ok) return
  discarded = true
  cancelDraftTimer()
  if (saving) await saving.catch(() => {})
  try {
    if (draftId.value) await invoke('draft_delete', { id: draftId.value })
  } catch (e) {
    discarded = false
    draftError.value = `Brouillon non supprimé : ${e}`
    return
  }
  emit('close', props.tabsId)
}

/** Rouvre un brouillon : son contenu et, s'il vient d'ici, l'état de la fenêtre. */
async function restoreDraft() {
  isLoading.value = true
  try {
    const loaded = await invoke<{ message: MessageDto; state: DraftState | null }>('draft_load', { id: props.draftId })
    const m = loaded.message
    const st = loaded.state
    draftId.value = m.id
    if (st) {
      if (st.account && accounts.value?.some(a => a.id === st.account)) form.account = st.account
      htmlMode.value = st.isHtml
      originMode.value = (st.mode || 'new') as ReplyMode
      originId.value = st.originalId ?? ''
      threadHeaders.inReplyTo = st.inReplyTo ?? ''
      threadHeaders.references = st.references ?? ''
    } else {
      // Brouillon d'un autre client : compte d'après l'expéditeur, format d'après le corps.
      const sender = emailOf(m.from)
      const account = accounts.value?.find(a => emailOf(a.email) === sender)
      if (account) form.account = account.id
      htmlMode.value = !!m.htmlBody
    }
    for (const field of ['to', 'cc'] as const) {
      form[field] = m[field] || ''
      for (const addr of splitEmails(m[field] || '')) recipients.value[field].push({ name: addr, email: addr })
    }
    if (st?.bcc.length) {
      form.bcc = st.bcc.join(',')
      for (const addr of st.bcc) recipients.value.bcc.push({ name: addr, email: addr })
      showBcc.value = true
    }
    form.subject = m.subject || ''
    if (htmlMode.value) {
      form.body = await adoptQuotedImages(sanitizeQuotedHtml(m.htmlBody || ''), m)
      editor.value?.commands.setContent(form.body)
    } else {
      editor.value?.commands.setContent(plainLinesToHtml((m.textBody ?? '').split('\n')))
      form.body = editor.value?.getText({ blockSeparator: '\n' }) ?? m.textBody ?? ''
    }
    // Pièces jointes : celles du brouillon, sauf les messages joints (repris de l'état).
    const forwarded = st?.messageAttachments ?? []
    for (const a of m.attachments) {
      if (forwarded.length && a.contentType.toLowerCase() === 'message/rfc822') continue
      attachments.value.push({ path: a.filename, name: a.filename, part: a.partId, messageId: m.id, isPart: true })
    }
    for (const f of forwarded) {
      attachments.value.push({ path: f.name, name: f.name, isPart: false, isMessage: true, messageId: f.messageId })
    }
  } catch (e) {
    errorMsg.value = `Brouillon illisible : ${e}`
  } finally {
    isLoading.value = false
  }
}

// Onglet fermé depuis la barre d'onglets : dernier enregistrement.
onBeforeUnmount(() => {
  if (!sent && !discarded) saveDraft()
})



// États du correcteur
const isCheckingSpelling = ref(false)
const spellingMatches = ref<LTMatch[]>([])
const errorOverlays = ref<ErrorOverlay[]>([])
const spellLanguage = ref('fr')
const editorAreaRef = ref<HTMLElement | null>(null) // Référence sur la zone de texte uniquement

// État du menu contextuel
const spellMenu = ref({
  show: false,
  x: 0,
  y: 0,
  isUpwards: false,   // Vrai si on est trop près du bas
  isLeftwards: false, // Vrai si on est trop près de la droite
  match: null as LTMatch | null
})



// --- 2. GESTION DES OFFSETS PROSEMIRROR ---
// LanguageTool reçoit du texte avec des retours à la ligne (\n). 
// Il faut synchroniser ce comptage avec les blocs de ProseMirror.
function offsetToProseMirrorPos(targetOffset: number): number {
  if (!editor.value) return 0
  let currentOffset = 0
  let resolvedPos = 0

  editor.value.state.doc.descendants((node, pos) => {
    if (resolvedPos) return false

    if (node.isText) {
      const textLen = node.text?.length || 0
      if (currentOffset + textLen >= targetOffset) {
        resolvedPos = pos + Math.max(0, targetOffset - currentOffset)
      }
      currentOffset += textLen
    } else if (node.isBlock) {
      if (pos > 0) currentOffset += 1
    }
  })

  return resolvedPos || 1
}

// --- 3. CALCUL DES SOULIGNEMENTS (OVERLAYS) ---
const updateOverlays = () => {
  if (!editor.value || spellingMatches.value.length === 0 || !editorAreaRef.value) {
    errorOverlays.value = []
    return
  }

  // On prend les coordonnées de la zone de texte EXACTE (sous la toolbar)
  const areaRect = editorAreaRef.value.getBoundingClientRect()

  errorOverlays.value = spellingMatches.value.map(match => {
    const startPos = offsetToProseMirrorPos(match.offset)
    const endPos = offsetToProseMirrorPos(match.offset + match.length)

    // Tiptap donne la position à l'écran
    const startCoords = editor.value!.view.coordsAtPos(startPos)
    const endCoords = editor.value!.view.coordsAtPos(endPos)

    return {
      match,
      bounds: {
        // CORRECTION MAJEURE ICI : on base le Top sur le "bottom" du curseur
        // On soustrait areaRect.top pour avoir la coordonnée locale
        // -2px pour placer la ligne exactement au ras du texte
        top: startCoords.bottom - areaRect.top - 2,
        left: startCoords.left - areaRect.left,
        width: Math.max(endCoords.left - startCoords.left, 5),
        height: 2 // On crée une simple div de 2px de haut avec un border-bottom !
      }
    }
  })
}

// --- 4. APPEL A LANGUAGETOOL ---
const checkSpelling = async () => {
  if (!editor.value) return

  // Extraction garantie pour LT : chaque paragraphe est séparé par \n
  const textToCheck = editor.value.state.doc.textBetween(0, editor.value.state.doc.content.size, '\n', '\n')

  if (!textToCheck.trim()) return

  isCheckingSpelling.value = true

  try {
    const params = new URLSearchParams()
    params.append('text', textToCheck)
    params.append('language', spellLanguage.value)

    const response = await fetch(props.config?.lthostport+'/v2/check', {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: params
    })

    if (!response.ok) throw new Error(`Erreur HTTP: ${response.status}`)

    const data = await response.json()
    spellingMatches.value = data.matches

    await nextTick()
    updateOverlays()

  } catch (error) {
    console.error("Erreur LT :", error)
    alert("Impossible de joindre le serveur LanguageTool.")
  } finally {
    isCheckingSpelling.value = false
  }
}

// --- 5. CORRECTION ET MENU ---
const openSpellMenu = (event: MouseEvent, match: LTMatch) => {
  const MENU_HEIGHT = 250;
  const MENU_WIDTH = 260;
  const spaceBelow = window.innerHeight - event.clientY;
  const spaceRight = window.innerWidth - event.clientX;

  spellMenu.value = {
    show: true,
    x: event.clientX,
    y: event.clientY,
    isUpwards: spaceBelow < MENU_HEIGHT,
    isLeftwards: spaceRight < MENU_WIDTH,
    match: match
  }
}

const closeSpellMenu = () => {
  spellMenu.value.show = false
}

const applyCorrection = (replacementValue: string) => {
  if (!spellMenu.value.match || !editor.value) return

  const match = spellMenu.value.match
  const startPos = offsetToProseMirrorPos(match.offset)
  const endPos = offsetToProseMirrorPos(match.offset + match.length)

  // Applique la correction à l'index exact sans casser le style HTML ni le texte
  editor.value.chain().focus()
    .deleteRange({ from: startPos, to: endPos })
    .insertContentAt(startPos, replacementValue)
    .run()

  closeSpellMenu()
  checkSpelling()
}

// Pour l'intégration AI Copilot (Remplacement de la méthode Quill)
// Si la réponse a été demandée sur une sélection, elle remplace cette sélection,
// à condition que le texte n'ait pas changé entre-temps ; sinon insertion au curseur.
const handleAiInsertion = (aiText: string, selection: CopilotSelection | null = null) => {
  if (!editor.value) return
  // aiText est déjà du HTML en blocs (Markdown rendu) : pas de <p> supplémentaire autour.
  const content = aiText
  const range = selection?.target as { from: number; to: number } | undefined
  const doc = editor.value.state.doc
  const stillThere = !!range && range.to <= doc.content.size
    && doc.textBetween(range.from, range.to, '\n') === selection!.text
  if (stillThere) {
    // Réponse d'un seul paragraphe : on insère son contenu en ligne pour ne pas couper
    // le paragraphe (TipTap laisserait des paragraphes vides autour du bloc inséré).
    const parsed = new DOMParser().parseFromString(aiText, 'text/html').body
    const single = parsed.children.length === 1 && parsed.firstElementChild?.tagName === 'P'
      && parsed.textContent?.trim() === parsed.firstElementChild.textContent?.trim()
    const replacement = single ? parsed.firstElementChild!.innerHTML : content
    editor.value.chain().focus().insertContentAt({ from: range!.from, to: range!.to }, replacement).run()
  } else {
    editor.value.chain().focus().insertContent(content).run()
  }
  editorSelection.value = null
}


// Nettoyage global
// onMounted(() => )
onUnmounted(() => {
  document.removeEventListener('click', closeSpellMenu)
  document.removeEventListener('click', closeToolbarMenus)
  if (editor.value) editor.value.destroy()
  inlineImages.forEach(img => URL.revokeObjectURL(img.url))
  inlineImages.clear()
}
)



</script>
<style scoped>
:deep(.tiptap-container) {
  width: 100%;
  height: 100%;
}

/* La zone de frappe réelle */
:deep(.ProseMirror) {
  width: 100%;
  min-height: 100%;
  /* Permet de cliquer n'importe où pour focus l'éditeur */
  padding: 1rem;
  outline: none;
  box-sizing: border-box;
  /* Empêche le padding de faire déborder la div */
  word-wrap: break-word;
  white-space: pre-wrap;
}

/* Base style HTML */
:deep(.ProseMirror p) {
  margin-bottom: 0.25em;
  font-size: medium;
}

:deep(.ProseMirror ul) {
  list-style-type: disc;
  padding-left: 1.5rem;
  margin-bottom: 0.75em;
}

:deep(.ProseMirror ol) {
  list-style-type: decimal;
  padding-left: 1.5rem;
  margin-bottom: 0.75em;
}

:deep(.ProseMirror h1) {
  font-size: xx-large;
}

:deep(.ProseMirror h2) {
  font-size: larger;
}

:deep(.ProseMirror h3) {
  font-size: 100%;
}


/* Liens, images et surlignage dans l'éditeur */
:deep(.ProseMirror a) {
  color: #2563eb;
  text-decoration: underline;
  cursor: text;
}
:deep(.ProseMirror img) {
  display: inline;
  max-width: 100%;
  height: auto;
}
:deep(.ProseMirror img.ProseMirror-selectednode) {
  outline: 2px solid #3b82f6;
}
:deep(.ProseMirror mark) {
  color: inherit;
  padding: 0 0.1em;
}

/* Style TEXTE BRUT (si isHtml est faux) */
.is-plain-text :deep(.ProseMirror) {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
  font-size: 13px;
  line-height: 1.5;
  color: #374151;
  /* gray-700 */
}

@media (prefers-color-scheme: dark) {
  .is-plain-text :deep(.ProseMirror) {
    color: #d4d4d8; /* zinc-300 */
  }
}

/* 
  Style global pour les citations dans Tiptap 
  (S'applique au blockquote natif généré par l'éditeur) 
*/
:deep(.ProseMirror blockquote) {
  border-left: 3px solid #3b82f6 !important; /* Barre bleue (Tailwind blue-500) */
  padding-left: 1rem !important;            /* Espace entre la barre et le texte */
  margin-left: 0.5rem !important;           /* Légère indentation globale */
  margin-right: 0 !important;
  color: #4b5563 !important;  
  margin-top: 0 !important;             
    margin-bottom: 0 !important;              /* Texte légèrement grisé (gray-600) */
}

/* Optionnel : Assurer que les paragraphes dans la citation ne cassent pas les marges */
:deep(.ProseMirror blockquote p) {
  margin-bottom: 0.2rem;
}
:deep(.ProseMirror blockquote p:last-child) {
  margin-bottom: 0;
}

/* Retire les marges de paragraphe en mode texte brut pour simuler un textarea */
.is-plain-text :deep(.ProseMirror p) {
  margin-bottom: 0;
  font-size: inherit;
  line-height: inherit;
}
</style>
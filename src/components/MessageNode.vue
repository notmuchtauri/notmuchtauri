<template>
  <div class="relative w-full" :data-message-id="message.id">

    <!-- Ligne verticale pour montrer la hiérarchie visuelle (visible à partir du niveau 1) -->
    <div v-if="depth > 0" class="absolute left-[-16px] top-6 bottom-0 w-0.5 bg-gray-200 dark:bg-zinc-700"></div>

    <!-- Carte du message -->
    <div class="border border-gray-200 dark:border-zinc-700 rounded-lg mb-3 shadow-sm transition-all duration-200 bg-white overflow-hidden dark:bg-zinc-900"
      :class="{ 'ml-8': depth > 0 }">
      <!-- Header du message (Cliquable pour Collapse) -->
      <!-- Header du message -->
      <div @click="toggle"
        class="cursor-pointer p-3 flex justify-between items-start sm:items-center hover:bg-gray-50 transition-colors dark:hover:bg-zinc-800"
        :class="{ 'bg-gray-100 border-b dark:bg-zinc-800': isExpanded }">
        <div class="flex items-start sm:items-center space-x-3 overflow-hidden">
          <!-- Avatar minimaliste -->
          <div
            class="w-8 h-8 mt-1 sm:mt-0 rounded-full bg-blue-100 text-blue-700 dark:bg-blue-900/40 dark:text-blue-300 flex items-center justify-center font-bold flex-shrink-0">
            {{ getInitials(message.from) }}
          </div>

          <div class="flex flex-col truncate">
            <!-- Ligne 1 : Nom + Badges -->
              <div class="flex items-center gap-2 flex-wrap">
                <span class="font-semibold text-gray-800 text-sm truncate dark:text-zinc-100">
                  {{ extractName(message.from) }}
                </span>

                <!-- Badges dynamiques des tags -->
                <div class="flex flex-wrap items-center gap-1.5">
                  <span v-for="tag in visibleTags" :key="tag" :class="[getTagStyle(tag).bg, getTagStyle(tag).text]"
                    class="group inline-flex items-center px-1.5 py-0.5 rounded text-[10px] font-semibold uppercase tracking-wider transition-colors border border-transparent hover:border-gray-300 dark:hover:border-zinc-700">
                    <!-- Icônes des tags (Gardez vos SVG définis dans la réponse précédente ici) -->
                    <svg v-if="getTagStyle(tag).icon === 'todo'" class="w-3 h-3 mr-1" fill="none" stroke="currentColor"
                      viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                        d="M9 12l2 2 4-4m6 2a9 9 0 11-18 0 9 9 0 0118 0z" />
                    </svg>
                    <!-- Icône Important/Flagged -->
                    <svg v-else-if="getTagStyle(tag).icon === 'important'" class="w-3 h-3 mr-1" fill="currentColor"
                      viewBox="0 0 20 20">
                      <path
                        d="M9.049 2.927c.3-.921 1.603-.921 1.902 0l1.07 3.292a1 1 0 00.95.69h3.462c.969 0 1.371 1.24.588 1.81l-2.8 2.034a1 1 0 00-.364 1.118l1.07 3.292c.3.921-.755 1.688-1.54 1.118l-2.8-2.034a1 1 0 00-1.175 0l-2.8 2.034c-.784.57-1.838-.197-1.539-1.118l1.07-3.292a1 1 0 00-.364-1.118L2.98 8.72c-.783-.57-.38-1.81.588-1.81h3.461a1 1 0 00.951-.69l1.07-3.292z" />
                    </svg>
                    <!-- Icône Brouillon -->
                    <svg v-else-if="getTagStyle(tag).icon === 'draft'" class="w-3 h-3 mr-1" fill="none"
                      stroke="currentColor" viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                        d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" />
                    </svg>
                    <!-- Icône Tag par défaut -->
                    <svg v-else class="w-3 h-3 mr-1" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                        d="M7 7h.01M7 3h5c.512 0 1.024.195 1.414.586l7 7a2 2 0 010 2.828l-7 7a2 2 0 01-2.828 0l-7-7A1.994 1.994 0 013 12V7a4 4 0 014-4z" />
                    </svg>



                    <span>{{ tag }}</span>

                    <!-- Croix de suppression (Visible au survol grâce à group-hover, ou légèrement grisée) -->
                    <!-- Le modificateur .stop empêche l'ouverture/fermeture de l'accordéon -->
                    <button @click.stop="handleRemoveTag(tag)"
                      class="ml-1 opacity-50 hover:opacity-100 hover:text-red-600 focus:outline-none transition-opacity rounded-full"
                      title="Supprimer ce tag">
                      <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                          d="M6 18L18 6M6 6l12 12" />
                      </svg>
                    </button>
                  </span>

                  <!-- Bouton Todo Rapide -->
                  <button @click.stop="toggleTodo"
                    class="ml-1 p-0.5 rounded text-gray-500 hover:bg-gray-200 transition-colors dark:text-zinc-400 dark:hover:bg-zinc-700"
                    :class="{ 'text-orange-500 bg-orange-100 hover:bg-orange-200 dark:bg-orange-900/30 dark:hover:bg-orange-900/50': localTags.includes('todo') }"
                    title="Marquer comme Todo">
                    <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <!-- Icône d'une liste de tâche (Check-square) -->
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                        d="M9 12l2 2 4-4m5.618-4.016A11.955 11.955 0 0112 2.944a11.955 11.955 0 01-8.618 3.04A12.02 12.02 0 003 9c0 5.591 3.824 10.29 9 11.622 5.176-1.332 9-6.03 9-11.622 0-1.042-.133-2.052-.382-3.016z" />
                    </svg>
                  </button>

                  <!-- Bouton d'ajout de tag personnalisé -->
                  <!-- Bouton d'ajout de tag personnalisé -->
                  <button @click.stop="openTagModal"
                    class="p-0.5 rounded text-gray-500 hover:bg-gray-200 hover:text-blue-500 transition-colors dark:text-zinc-400 dark:hover:bg-zinc-700"
                    title="Ajouter un tag">
                    <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <!-- Icône Plus -->
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                        d="M12 6v6m0 0v6m0-6h6m-6 0H6" />
                    </svg>
                  </button>

                </div>
              </div>

            <!-- Ligne 2 : Aperçu du texte -->
            <span v-if="!isExpanded" class="text-xs text-gray-500 truncate mt-0.5 dark:text-zinc-400">
              {{ snippet }}
            </span>
          </div>
        </div>

        <div class="flex items-center space-x-4 flex-shrink-0 text-sm text-gray-600 ml-2 dark:text-zinc-400">
          <span>{{ formattedDate }}</span>
          <svg class="w-5 h-5 transform transition-transform" :class="isExpanded ? 'rotate-180' : ''" fill="none"
            stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 9l-7 7-7-7" />
          </svg>
        </div>
      </div>
      <!-- Corps du message (Affiché si isExpanded est true) -->
      <div v-show="isExpanded" class="p-4 bg-white dark:bg-zinc-900">
        <div class="mb-4 bg-gray-50 dark:bg-zinc-800/50 p-4 rounded-lg border border-gray-200 dark:border-zinc-800">
          <!-- Header with Actions -->
          <div class="flex justify-between items-start mb-4">
            <div class="space-y-1 text-sm text-gray-600 dark:text-zinc-400">
              <div class="flex items-center gap-2">
                <span class="font-semibold text-gray-700 dark:text-zinc-300 w-8" >De :</span>
                {{ message.from }}
                <button v-if="senderEmail && !isOwnMessage && senderIsContact === false" type="button" data-add-contact
                  class="text-xs px-1.5 py-0.5 rounded border border-gray-300 text-gray-600 hover:bg-gray-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
                  title="Ajouter l'expéditeur au carnet d'adresses" @click.stop="addSenderToContacts">👤+ Ajouter aux contacts</button>
                <span v-else-if="senderIsContact && addedNow" class="text-xs text-green-700 dark:text-green-400" data-contact-added>✓ Ajouté aux contacts</span>
                <span v-if="contactError" class="text-xs text-red-600 dark:text-red-400">{{ contactError }}</span>
              </div>
              <div class="flex items-center gap-2">
                <span class="font-semibold text-gray-700 dark:text-zinc-300 w-8">À :</span>
                {{ message.to }}
              </div>
              <div v-if="message.cc" class="flex items-center gap-2">
                <span class="font-semibold text-gray-700 dark:text-zinc-300 w-20" >Cc :</span>
                {{ message.cc }}
              </div>
            </div>

            <!-- Action Buttons -->
            <div class="flex flex-wrap gap-2 w-200">
    <!-- Boutons existants -->
              <button @click="replyFunction(message, message.subject, 'reply')"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-blue-600 bg-blue-50 hover:bg-blue-100 dark:bg-blue-900/30 dark:text-blue-400 dark:hover:bg-blue-900/50 rounded-md transition-colors border border-blue-200 dark:border-blue-800">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 10h18M7 14l-5 5 5 5 5-5-5-5z" />
                </svg>
                Répondre
              </button>

              <button @click="replyFunction(message, message.subject, 'reply-all')"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4.5v15m6-6h.01M6 12h.01M12 12h.01" />
                </svg>
                Répondre à tous
              </button>

              <button @click="replyFunction(message, message.subject, 'forward')"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M14 5l2 2m0 0l2-2m-2 2l-2-2m2 12l2-2m0 0l2 2m-2-2l-2 2m-7-14a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V6a2 2 0 00-2-2H7z" />
                </svg>
                Transférer
              </button>

              <button @click="replyFunction(message, message.subject, 'forward-attachment')" data-forward-attachment
                title="Transférer le message d'origine intact, en pièce jointe (.eml)"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15.172 7l-6.586 6.586a2 2 0 102.828 2.828l6.414-6.586a4 4 0 00-5.656-5.656l-6.415 6.585a6 6 0 108.486 8.486L20.5 13" />
                </svg>
                Transférer en PJ
              </button>

              <!-- NOUVEAUX BOUTONS -->
              
              <!-- Brouillon : le reprendre dans la fenêtre de rédaction -->
              <button v-if="isDraft" @click="openDraft(message.id, message.subject)" data-resume-draft
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-white bg-blue-600 hover:bg-blue-700 rounded-md transition-colors">
                📝 Reprendre le brouillon
              </button>

              <!-- Éditer comme nouveau : seulement pour un message envoyé depuis un des comptes -->
              <button v-if="isOwnMessage" @click="editAsNew(message)" data-edit-as-new
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z" />
                </svg>
                Éditer comme nouveau 
              </button>

              <!-- Traduire avec l'IA (si un modèle est configuré) -->
              <button v-if="hasLlm" @click="toggleTranslation" :disabled="translating" data-translate
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-violet-700 bg-violet-50 hover:bg-violet-100 dark:bg-violet-900/30 dark:text-violet-300 rounded-md transition-colors border border-violet-200 dark:border-violet-800 disabled:opacity-60 dark:hover:bg-violet-900/50">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 5h12M9 3v2m1.048 9.5A18.022 18.022 0 016.412 9m6.088 9h7M11 21l5-10 5 10M12.751 5C11.783 10.77 8.07 15.61 3 18.129" />
                </svg>
                {{ translating ? 'Traduction…' : translation ? "Masquer la traduction" : 'Traduire' }}
              </button>

              <!-- Transformer en tâche (Icône Check-list) -->
              <button v-if="config().rmtmmail && config().rmtmmail !==''" @click="convertToTask(message)"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5H7a2 2 0 00-2 2v12a2 2 0 002 2h10a2 2 0 002-2V7a2 2 0 00-2-2h-2M9 5a2 2 0 002 2h2a2 2 0 002-2M9 5a2 2 0 012-2h2a2 2 0 012 2m-6 9l2 2 4-4" />
                </svg>
                Tâche
              </button>

              <!-- Transformer en RDV (Icône Calendrier) -->
              <button v-if="config().calendaremail && config().calendaremail !==''" @click="convertToEvent(message)"
                class="flex items-center gap-1 px-3 py-1.5 text-xs font-medium text-gray-600 bg-white hover:bg-gray-100 dark:text-zinc-400 dark:bg-zinc-800 dark:hover:bg-zinc-700 rounded-md transition-colors border border-gray-300 dark:border-zinc-700">
                <svg class="w-3 h-3" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 7V3m8 4V3m-9 8h10M5 21h14a2 2 0 002-2V7a2 2 0 00-2-2H5a2 2 0 00-2 2v12a2 2 0 002 2z" />
                </svg>
                RDV
              </button>
            </div>
          </div>
        </div>

        <!-- Contenu (HTML prioritaire, sinon Texte) -->
        <InvitationCard v-if="message.invitation" :invitation="message.invitation" :message-id="message.id"
          :tags="message.tags" @answered="onInvitationAnswered" />
        <div :style="{ zoom: mailZoom }" data-mail-body>
          <EmailHtml v-if="processedHtml" :html="processedHtml" :pref="config()?.html_dark_mode"
            :remote-allowed="remoteImagesAllowed" :sender="senderEmail || undefined" @trust-sender="trustImageSender" />

          <pre v-else-if="message.textBody"
            class="whitespace-pre-wrap font-sans text-sm text-gray-800 dark:text-zinc-100">{{ message.textBody }}</pre>
          <div v-else class="italic text-gray-500 text-sm dark:text-zinc-400">Ce message est vide.</div>
        </div>

        <!-- Traduction, sous l'original -->
        <div v-if="translating || translation || translationError" data-translation
          class="mt-4 p-3 rounded-lg border border-violet-200 bg-violet-50/50 dark:bg-zinc-900 text-sm dark:border-violet-800">
          <div class="flex items-center justify-between mb-2 text-xs text-violet-700 dark:text-violet-300">
            <span class="font-semibold uppercase tracking-wider">
              Traduction<template v-if="translation"> ({{ translation.language }})</template>
            </span>
            <span v-if="translating && progress.total > 1">{{ progress.done }} / {{ progress.total }} morceaux</span>
            <button v-else-if="translation" type="button" class="hover:underline" @click="hideTranslation">Revenir à l'original</button>
          </div>
          <p v-if="translationError" class="text-red-600 dark:text-red-400">
            {{ translationError }}
            <button type="button" class="ml-2 underline" @click="translate">Réessayer</button>
          </p>
          <p v-else-if="translating" class="text-gray-500 italic dark:text-zinc-400">Traduction en cours…</p>
          <template v-else-if="translation">
            <pre class="whitespace-pre-wrap font-sans text-gray-800 dark:text-zinc-200">{{ translation.text }}</pre>
            <p v-if="translation.truncated" class="mt-2 text-xs text-amber-700 dark:text-amber-300">Message très long : seul le début a été traduit.</p>
          </template>
        </div>

        <!-- Pièces jointes (si présentes) -->
        <!-- Pièces jointes (si présentes) -->
        <PdfViewerModal v-if="pdfPreview" :message-id="message.id" :part-id="pdfPreview.partId"
          :filename="pdfPreview.filename" @close="pdfPreview = null"
          @open-external="openAttachment(pdfPreview); pdfPreview = null"
          @save="downloadAttachment(pdfPreview); pdfPreview = null" />
        <div v-if="message.attachments.length > 0" class="mt-6 pt-4 border-t border-gray-100 dark:border-zinc-800">
          <p class="text-xs font-semibold text-gray-500 mb-2 uppercase tracking-wider dark:text-zinc-400">Pièces jointes</p>

          <div class="flex flex-wrap gap-2">
            <div v-for="att in message.attachments" :key="att.partId" class="flex flex-col">
              <div class="group flex items-center rounded text-sm transition-colors"
                :class="downloadingParts.has(att.partId) ? 'bg-blue-50 text-blue-600 dark:bg-blue-900/30 dark:text-blue-400' : 'bg-gray-100 hover:bg-gray-200 text-gray-700 dark:bg-zinc-800 dark:hover:bg-zinc-700 dark:text-zinc-300'">
                <!-- Clic principal : ouvrir avec l'application par défaut -->
                <button type="button" @click="onAttachmentClick(att)" :disabled="downloadingParts.has(att.partId)"
                  class="flex items-center space-x-2 pl-3 pr-2 py-2 cursor-pointer"
                  :title="isPdf(att) ? 'Aperçu du PDF' : 'Ouvrir avec l\'application par défaut'">
                  <svg v-if="downloadingParts.has(att.partId)" class="animate-spin w-4 h-4 text-blue-600 dark:text-blue-400"
                    xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
                    <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                    <path class="opacity-75" fill="currentColor"
                      d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z">
                    </path>
                  </svg>
                  <!-- Trombone -->
                  <svg v-else class="w-4 h-4 text-gray-500 group-hover:text-blue-500 transition-colors dark:text-zinc-400" fill="none"
                    stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                      d="M15.172 7l-6.586 6.586a2 2 0 102.828 2.828l6.414-6.586a4 4 0 00-5.656-5.656l-6.415 6.585a6 6 0 108.486 8.486L20.5 13" />
                  </svg>
                  <span class="truncate max-w-xs font-medium">{{ att.filename }}</span>
                </button>
                <!-- Action secondaire : enregistrer sous -->
                <button type="button" @click="downloadAttachment(att)" :disabled="downloadingParts.has(att.partId)"
                  class="px-2 py-2 border-l border-gray-200 text-gray-500 hover:text-blue-600 cursor-pointer dark:border-zinc-800 dark:text-zinc-400"
                  title="Enregistrer sous…">
                  <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2"
                      d="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-4l-4 4m0 0l-4-4m4 4V4" />
                  </svg>
                </button>
              </div>
              <p v-if="attachmentErrors.get(att.partId)" class="mt-1 max-w-xs text-xs text-red-600 dark:text-red-400">
                {{ attachmentErrors.get(att.partId) }}
              </p>
            </div>
          </div>
        </div>
        <QuickReplies v-if="showQuickReplies" :message="message"
          @pick="(text: string) => replyFunction(message, message.subject, 'reply', text)" />
      </div>
    </div>

    <!-- Récursion : Affichage des réponses en dessous du message parent -->
    <div v-if="message.replies && message.replies.length > 0" class="w-full">
      <MessageNode v-for="reply in message.replies" :key="reply.id" :message="reply" :depth="depth + 1"
        :initially-expanded="false" />
    </div>

  </div>
  <!-- Modale de création de Tag (Téléportée à la racine de l'application) -->
  <Teleport to="body">
    <!-- Uniquement visible si isTagModalOpen est true -->
    <div v-if="isTagModalOpen"
      role="dialog" aria-modal="true"
      class="fixed inset-0 z-[100] flex items-center justify-center p-4 bg-gray-900 bg-opacity-40 backdrop-blur-sm transition-opacity"
      @click="closeTagModal">
      <!-- @click.stop empêche le clic sur la modale de fermer la modale (qui est géré par l'overlay bg-gray-900 au-dessus) -->
      <div @click.stop class="bg-white rounded-xl shadow-2xl w-full max-w-sm overflow-hidden transform transition-all dark:bg-zinc-900">
        <div class="px-6 py-4">
          <h3 class="text-lg font-semibold text-gray-900 mb-2 dark:text-zinc-100">Ajouter un tag</h3>
          <p class="text-sm text-gray-500 mb-4 dark:text-zinc-400">Saisissez le nom du nouveau tag pour ce message.</p>

          <!-- L'événement @keyup.enter valide, @keyup.esc ferme la modale -->
          <input ref="tagInputRef" v-model="newTagValue" @keyup.enter="confirmCustomTag" @keyup.escape="closeTagModal"
            type="text" placeholder="Ex: urgent, projet-x, a-lire..."
            class="w-full px-3 py-2 border border-gray-300 rounded-lg shadow-sm focus:outline-none focus:ring-2 focus:ring-blue-500 focus:border-blue-500 text-sm dark:border-zinc-700" />
        </div>

        <div
          class="px-6 py-3 bg-gray-50 flex flex-row-reverse space-x-2 space-x-reverse rounded-b-xl border-t border-gray-100 dark:bg-zinc-800/50 dark:border-zinc-800">
          <button @click="confirmCustomTag"
            class="px-4 py-2 text-sm font-medium text-white bg-blue-600 hover:bg-blue-700 rounded-lg shadow-sm focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 transition-colors">
            Ajouter
          </button>
          <button @click="closeTagModal"
            class="px-4 py-2 text-sm font-medium text-gray-700 bg-white border border-gray-300 hover:bg-gray-50 rounded-lg shadow-sm focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-blue-500 transition-colors dark:text-zinc-300 dark:bg-zinc-900 dark:border-zinc-700 dark:hover:bg-zinc-800">
            Annuler
          </button>
        </div>
      </div>
    </div>
  </Teleport>
<!-- La modale téléportée -->
  <RtmTaskModal 
    :is-open="isTaskModalOpen" 
    :message="selectedMessageForTask" 
    @close="isTaskModalOpen = false"
    @task-created="onTaskCreated"
  />

  <IcsEventModal 
    :is-open="isEventModalOpen" 
    :message="selectedMessageForEvent" 
    @close="isEventModalOpen = false"
    @event-created="isEventModalOpen = false"
  />
</template>

<script setup lang="ts">
import { ref, computed, PropType, onMounted, onUnmounted, watch, nextTick, inject, type Ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AttachmentDto, MessageDto,AppConfig } from '../types' // Ajustez le chemin
import { invoke } from '@tauri-apps/api/core'
import { save } from '@tauri-apps/plugin-dialog' // ou '@tauri-apps/api/dialog' (v1)
import { defaultSavePath } from '../utils/dialogDir'
import RtmTaskModal from './RtmTaskModal.vue'
import IcsEventModal from './IcsEventModal.vue'
import PdfViewerModal from './PdfViewerModal.vue'
import InvitationCard from './InvitationCard.vue'
import QuickReplies from './QuickReplies.vue'
import EmailHtml from './EmailHtml.vue'
import { mailZoom } from '../composables/useUiPrefs'
import { emailOf, isOwnAddress } from '../utils/ownAddress'
import { contactsVersion, displayNameOf, emptyContact } from '../utils/contacts'

const props = defineProps({
  message: {
    type: Object as PropType<MessageDto>,
    required: true
  },
  depth: {
    type: Number,
    default: 0
  },
  initiallyExpanded: {
    type: Boolean,
    default: false
  }
})



const replyFunction: (message: MessageDto, subject: string,
  replyMode: 'reply' | 'reply-all' | 'forward' | 'forward-attachment' | 'new' | 'editasnew' | 'none',
  initialText?: string
) => void = inject(/* key */ 'replyFunction')!

const config:  ()=>AppConfig = inject(/* key */ 'appConfig')!



/**
 * Ouvre l'éditeur en reprenant le contenu exact du message
 * pour l'envoyer comme un nouveau mail (utile pour réutiliser un modèle ou relancer)
 */
const editAsNew = (message: MessageDto) => {
  // On passe le message original, son sujet tel quel, et le mode 'editasnew'
  replyFunction(message, message.subject, 'editasnew')
}

// État local pour le toggle
// Déplié par défaut : le message le plus récent du fil et les non lus.
const latestMessageId = inject<Ref<string | null>>('latestMessageId', ref(null))
const isExpanded = ref(
  props.initiallyExpanded
  || props.message.id === latestMessageId.value
  || props.message.tags.includes('unread')
)

// Garde les tags affichés en phase avec la réponse envoyée.
const onInvitationAnswered = (partstat: 'ACCEPTED' | 'TENTATIVE' | 'DECLINED') => {
  const tag = `invitation-${partstat.toLowerCase()}`
  props.message.tags = [...props.message.tags.filter(t => !t.startsWith('invitation-')), tag]
}

// Réponses rapides IA : sous le dernier message du fil, si un modèle est configuré.
const showQuickReplies = computed(() => {
  const llm = config()?.llm
  return props.message.id === latestMessageId.value && !!llm?.api_url && !!llm?.model
})

const toggle = () => {
  isExpanded.value = !isExpanded.value
}

// --- Traduction (IA, à la demande) ---
/** Message envoyé par l'un des comptes de l'application (« Éditer comme nouveau »). */
const isOwnMessage = computed(() => isOwnAddress(props.message.from, config()?.accounts))
const isDraft = computed(() => props.message.tags.includes('draft') && !props.message.tags.includes('deleted'))
const openDraft: (id: string, subject?: string) => void = inject('openDraft', () => {})

// Images distantes : chargées si le réglage le permet ou si l'expéditeur est de confiance.
const senderEmail = computed(() => emailOf(props.message.from))

// --- Carnet d'adresses : « Ajouter aux contacts » ---
const senderIsContact = ref<boolean | null>(null)
const addedNow = ref(false)
const contactError = ref('')
async function checkSenderContact() {
  if (!senderEmail.value) { senderIsContact.value = null; return }
  senderIsContact.value = await invoke<boolean>('contact_has_email', { email: senderEmail.value }).catch(() => null)
}
watch([senderEmail, contactsVersion], checkSenderContact, { immediate: true })
async function addSenderToContacts() {
  contactError.value = ''
  try {
    await invoke('contact_save', {
      contact: { ...emptyContact(), fullName: displayNameOf(props.message.from), emails: [senderEmail.value] },
    })
    addedNow.value = true
    senderIsContact.value = true
    contactsVersion.value++
  } catch (e) {
    contactError.value = String(e)
  }
}
const remoteImagesAllowed = computed(() => {
  const c = config()
  return c?.remote_images === 'allow'
    || (!!senderEmail.value && (c?.trusted_image_senders ?? []).includes(senderEmail.value))
})
async function trustImageSender(email: string) {
  try {
    const senders = await invoke<string[]>('set_image_sender_trusted', { email, trusted: true })
    const c = config()
    if (c) c.trusted_image_senders = senders // config de l'application, réactive : tous les messages suivent
  } catch (e) {
    alert(`Expéditeur non enregistré : ${e}`)
  }
}
const hasLlm = computed(() => !!config()?.llm?.api_url && !!config()?.llm?.model)
const translation = ref<{ text: string; language: string; truncated: boolean } | null>(null)
const translating = ref(false)
const translationError = ref('')
const progress = ref({ done: 0, total: 0 })
let unlistenProgress: UnlistenFn | null = null

const hideTranslation = () => {
  translation.value = null
  translationError.value = ''
}

const translate = async () => {
  const body = props.message.htmlBody || props.message.textBody || ''
  translating.value = true
  translationError.value = ''
  progress.value = { done: 0, total: 0 }
  unlistenProgress ??= await listen<{ messageId: string; done: number; total: number }>('translation-progress', e => {
    if (e.payload.messageId === props.message.id) progress.value = { done: e.payload.done, total: e.payload.total }
  })
  try {
    translation.value = await invoke('translate_message', {
      messageId: props.message.id,
      body,
      isHtml: !!props.message.htmlBody,
    })
  } catch (e) {
    translationError.value = `Traduction impossible : ${e}`
  } finally {
    translating.value = false
  }
}

const toggleTranslation = () => (translation.value ? hideTranslation() : translate())
onUnmounted(() => unlistenProgress?.())

// --- NOUVEAU : HTML asynchrone ---
// On crée une ref qui contient le HTML de base, et qu'on va modifier
const processedHtml = ref(props.message.htmlBody || '')

const downloadingParts = ref<Set<number>>(new Set())
const attachmentErrors = ref<Map<number, string>>(new Map())

// Ouvre la pièce jointe avec l'application par défaut de l'OS.
// Le backend refuse les types exécutables : l'erreur est affichée sous la pièce jointe.
const pdfPreview = ref<AttachmentDto | null>(null)

const isPdf = (att: AttachmentDto) =>
  att.contentType === 'application/pdf' || att.filename.toLowerCase().endsWith('.pdf')

// Clic sur une pièce jointe : aperçu intégré pour les PDF, application de l'OS sinon.
const onAttachmentClick = (att: AttachmentDto) => {
  if (isPdf(att)) {
    attachmentErrors.value.delete(att.partId)
    pdfPreview.value = att
  } else {
    openAttachment(att)
  }
}

const openAttachment = async (att: AttachmentDto) => {
  if (downloadingParts.value.has(att.partId)) return
  attachmentErrors.value.delete(att.partId)
  downloadingParts.value.add(att.partId)
  try {
    await invoke('open_message_part', {
      messageId: props.message.id,
      partId: att.partId,
      filename: att.filename
    })
  } catch (error) {
    attachmentErrors.value.set(att.partId, String(error))
  } finally {
    downloadingParts.value.delete(att.partId)
  }
}



const downloadAttachment = async (att: AttachmentDto) => {
  if (downloadingParts.value.has(att.partId)) return // Évite les doubles clics
  attachmentErrors.value.delete(att.partId)

  try {
    // 1. Ouvrir la boîte de dialogue de sauvegarde native
    const filePath = await save({
      defaultPath: await defaultSavePath(att.filename),
      title: 'Enregistrer la pièce jointe'
    })

    // Si l'utilisateur annule la boîte de dialogue, filePath est null
    if (!filePath) return

    // 2. Début du téléchargement (UI)
    downloadingParts.value.add(att.partId)

    // 3. Appel au backend Rust pour sauvegarder le fichier
    await invoke('save_message_part', {
      messageId: props.message.id,
      partId: att.partId,
      outputPath: filePath
    })

  } catch (error) {
    console.error('Erreur lors du téléchargement :', error)
    attachmentErrors.value.set(att.partId, String(error))
    // Optionnel: Afficher une notification d'erreur à l'utilisateur
  } finally {
    // 4. Fin du téléchargement (UI)
    downloadingParts.value.delete(att.partId)
  }
}

// --- Gestion des tags ---
interface TagStyle {
  bg: string;
  text: string;
  icon: 'todo' | 'attachment' | 'important' | 'tag' | 'draft';
}

const getTagStyle = (tag: string): TagStyle => {
  const t = tag.toLowerCase()
  if (t === 'todo') {
    return { bg: 'bg-orange-100', text: 'text-orange-700', icon: 'todo' }
  }
  if (t === 'attachment') {
    return { bg: 'bg-gray-100', text: 'text-gray-700', icon: 'attachment' }
  }
  if (t === 'flagged' || t === 'important') {
    return { bg: 'bg-yellow-100', text: 'text-yellow-700', icon: 'important' }
  }
  if (t === 'draft') {
    return { bg: 'bg-red-100', text: 'text-red-700', icon: 'draft' }
  }
  // Style par défaut pour les autres tags (ex: lists, irisa-dir...)
  return { bg: 'bg-blue-50', text: 'text-blue-600', icon: 'tag' }
}



// 1. État local pour les tags (pour ne pas muter props.message.tags)
const localTags = ref<string[]>([...props.message.tags])

// Synchronisation si le parent force une mise à jour des données
watch(() => props.message.tags, (newTags) => {
  localTags.value = [...newTags]
})

// On remplace props.message.tags par localTags.value dans visibleTags
const visibleTags = computed(() => {
  const hiddenTags = ['inbox', 'unread', 'replied']
  return localTags.value.filter(tag => !hiddenTags.includes(tag.toLowerCase()))
})

// 2. Fonction d'ajout (Optimiste)
const handleAddTag = async (tag: string) => {
  const normalizedTag = tag.trim().toLowerCase()
  if (!normalizedTag || localTags.value.includes(normalizedTag)) return

  // Sauvegarde avant modification
  const prevTags = [...localTags.value]
  // Mise à jour immédiate de l'UI
  localTags.value.push(normalizedTag)

  try {
    await invoke('modify_message_tag', {
      messageId: props.message.id,
      tag: normalizedTag,
      action: 'add'
    })
  } catch (error) {
    console.error(`Erreur lors de l'ajout du tag ${normalizedTag}:`, error)
    localTags.value = prevTags // Rollback en cas d'erreur
  }
}

// 3. Fonction de suppression (Optimiste)
const handleRemoveTag = async (tag: string) => {
  // Sauvegarde avant modification
  const prevTags = [...localTags.value]
  // Mise à jour immédiate de l'UI
  localTags.value = localTags.value.filter(t => t !== tag)

  try {
    await invoke('modify_message_tag', {
      messageId: props.message.id,
      tag: tag,
      action: 'remove'
    })
  } catch (error) {
    console.error(`Erreur lors de la suppression du tag ${tag}:`, error)
    localTags.value = prevTags // Rollback en cas d'erreur
  }
}

// 4. Action rapides pour les boutons
const toggleTodo = () => {
  if (localTags.value.includes('todo')) {
    handleRemoveTag('todo')
  } else {
    handleAddTag('todo')
  }
}

// --- État de la modale d'ajout de tag ---
const isTagModalOpen = ref(false)
const newTagValue = ref('')
const tagInputRef = ref<HTMLInputElement | null>(null)

// Ouvre la modale
const openTagModal = async () => {
  newTagValue.value = '' // Réinitialise le champ
  isTagModalOpen.value = true

  // Attend que la modale soit affichée dans le DOM puis donne le focus au champ texte
  await nextTick()
  if (tagInputRef.value) {
    tagInputRef.value.focus()
  }
}

// Confirme l'ajout
const confirmCustomTag = () => {
  const tag = newTagValue.value.trim()
  if (tag) {
    handleAddTag(tag)
  }
  isTagModalOpen.value = false
}

// Annule
const closeTagModal = () => {
  isTagModalOpen.value = false
}

// --- Fonctions utilitaires d'affichage ---
onMounted(async () => {

  if (isExpanded.value === true) {
    try {
      props.message.tags = props.message.tags.filter(tag => tag.toLowerCase() !== 'unread')
      await invoke('modify_message_tag', {
        messageId: props.message.id,
        tag: 'unread',
        action: 'remove'
      })
    } catch (error) {
      console.error(`Erreur lors du retrait du tag remove:`, error)
    }

  }




  // Si le message n'a pas d'images inline ou pas de HTML, on s'arrête là
  if (!props.message.htmlBody ) return

  let tempHtml = props.message.htmlBody

  if ( props.message.inlineImages.length === 0)
  {
    processedHtml.value = tempHtml;
    return;

  }

  for (const img of props.message.inlineImages) {
    if (!img.contentId) continue

    // Notmuch retourne parfois le content-id avec des chevrons, ex: <mon-image@domaine.com>
    // Dans le HTML, l'attribut src est souvent src="cid:mon-image@domaine.com"
    const rawCid = img.contentId.replace(/^<|>$/g, '')

    try {
      // 1. Demander le binaire encodé en base64 au backend Rust
      const base64Data: string = await invoke('get_message_part', {
        messageId: props.message.id,
        partId: img.partId
      })

      // 2. Construire l'URL Base64
      const mimeType = img.contentType || 'image/png'
      const dataUrl = `data:${mimeType};base64,${base64Data}`

      // 3. Échapper le CID au cas où il contient des caractères spéciaux (points, +...)
      const safeCid = rawCid.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

      // 4. Remplacer 'cid:VOTRE_ID' partout dans le HTML (src="", background-image, etc.)
      const regex = new RegExp(`cid:${safeCid}`, 'gi')
      tempHtml = tempHtml.replace(regex, dataUrl)


    } catch (error) {
      console.error(`Impossible de charger l'image inline CID: ${rawCid}`, error)
    }
  }

  // 5. Mettre à jour la vue avec le HTML modifié
  processedHtml.value = tempHtml;
})



// Formater la date proprement
const formattedDate = computed(() => {
  if (!props.message.date) return ''
  const d = new Date(props.message.date)
  if (isNaN(d.getTime())) return props.message.date
  return new Intl.DateTimeFormat('fr-FR', {
    day: '2-digit', month: 'short', year: 'numeric',
    hour: '2-digit', minute: '2-digit'
  }).format(d)
})

// Extraire "Prénom Nom" depuis "Prénom Nom <email@domaine.com>"
const extractName = (fromRaw: string) => {
  const match = fromRaw.match(/^([^<]+)/)
  return match ? match[1].replace(/"/g, '').trim() : fromRaw
}

// Générer les initiales (ex: "Olivier Barais" -> "OB")
const getInitials = (fromRaw: string) => {
  const name = extractName(fromRaw)
  const parts = name.split(' ').filter(p => p.length > 0)
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase()
  if (parts.length === 1) return parts[0].substring(0, 2).toUpperCase()
  return '?'
}

// Petit aperçu du corps du message quand il est fermé
const snippet = computed(() => {
  const text = props.message.textBody || ''
  const clean = text.replace(/\s+/g, ' ').trim()
  return clean.length > 80 ? clean.substring(0, 80) + '...' : clean || '(Contenu HTML / Sans texte)'
})

// (Vos autres imports et variables)
const isTaskModalOpen = ref(false)
const selectedMessageForTask = ref<MessageDto | null>(null)

const convertToTask = (message: MessageDto) => {
  selectedMessageForTask.value = message
  isTaskModalOpen.value = true
}

const onTaskCreated = () => {
  
}

const isEventModalOpen = ref(false)
const selectedMessageForEvent = ref<MessageDto | null>(null)

const convertToEvent = (message: MessageDto) => {
  selectedMessageForEvent.value = message
  isEventModalOpen.value = true
}
</script>

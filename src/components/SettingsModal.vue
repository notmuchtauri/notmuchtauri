<template>
  <div>
    <!-- Bouton pour ouvrir la modale -->
    <button 
      @click="openModal" 
      class="flex items-center px-3 py-2 text-sm font-medium text-gray-700 bg-white border border-gray-300 rounded-md hover:bg-gray-50 focus:outline-none focus:ring-2 focus:ring-blue-500 transition-colors dark:text-zinc-300 dark:bg-zinc-900 dark:border-zinc-700 dark:hover:bg-zinc-800"
      title="Paramètres"
    >
      <svg class="w-4 h-4 text-gray-500 dark:text-zinc-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 002.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 001.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 00-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 00-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 00-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 00-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 001.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065z" />
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 12a3 3 0 11-6 0 3 3 0 016 0z" />
      </svg>
    </button>

    <!-- Modale Téléportée -->
    <Teleport to="body">
      <div 
        v-if="isOpen" 
        role="dialog" aria-modal="true"
        class="fixed inset-0 z-[100] flex items-center justify-center p-4 bg-gray-900 bg-opacity-50 backdrop-blur-sm"
        @click="closeModal"
      >
        <!-- Conteneur de la modale -->
        <div 
          @click.stop 
          class="bg-white dark:bg-zinc-900 rounded-xl shadow-2xl w-full max-w-[90vw] flex flex-col max-h-[90vh] overflow-hidden"
        >
          <!-- Header -->
          <div class="px-6 py-4 border-b border-gray-200 dark:border-zinc-800 flex justify-between items-center bg-gray-50 dark:bg-zinc-950">
            <h2 class="text-lg font-bold text-gray-800 dark:text-zinc-100">Configuration de l'application</h2>
            <button @click="closeModal" class="text-gray-500 hover:text-gray-600 dark:hover:text-zinc-300 dark:text-zinc-400">
              <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" /></svg>
            </button>
          </div>

          <!-- Body (Scrollable) -->
          <div class="p-6 overflow-y-auto flex-1 space-y-8">
            
            <!-- Section : Paramètres Généraux -->
            <section>
              <h3 class="text-sm font-semibold text-gray-500 uppercase tracking-wider mb-4 border-b pb-2 dark:border-zinc-800 dark:text-zinc-400">Paramètres Généraux</h3>
              <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
               <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Fichier de configuration mbsync</label>
                  <input v-model="localConfig.mbsyncrc_path" type="text" placeholder="~/.mbsyncrc" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Fichier de configuration msmtprc</label>
                  <input v-model="localConfig.msmtprc_path" type="text" placeholder="~/.msmtprc" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Dossier d'envoi par défaut</label>
                  <input v-model="localConfig.default_sent_folder" type="text" placeholder="Sent" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Limite de messages</label>
                  <input v-model.number="localConfig.limit" type="number" placeholder="1000" class="form-input" />
                </div>
                
                <!-- Nouveaux champs généraux -->
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Email RTM (Tâches)</label>
                  <input v-model="localConfig.rmtmmail" type="email" placeholder="username+abc@rmilk.com" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Email Agenda (ICS)</label>
                  <input v-model="localConfig.calendaremail" type="email" placeholder="mon-agenda@domaine.com" class="form-input" />
                </div>
                <div class="md:col-span-2">
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Hôte LanguageTool</label>
                  <input v-model="localConfig.lthostport" type="text" placeholder="http://localhost:8081" class="form-input" />
                </div>
                <label class="md:col-span-2 flex items-center gap-2 text-sm text-gray-700 dark:text-zinc-300" data-setting-notifications>
                  <input v-model="notificationsEnabled" type="checkbox" />
                  Notifications de bureau pour les nouveaux messages
                  <span class="text-xs text-gray-500 dark:text-zinc-400">(boîte de réception, hors listes de diffusion et fils en sourdine)</span>
                </label>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1" for="setting-density">Densité de la liste</label>
                  <select id="setting-density" v-model="density" class="form-input" data-setting-density>
                    <option value="comfortable">Confortable</option>
                    <option value="compact">Compacte : une ligne par fil</option>
                  </select>
                  <p class="mt-1 text-xs text-gray-600 dark:text-zinc-400">Appliquée tout de suite, propre à cet ordinateur.</p>
                </div>
                <div class="md:col-span-2">
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1" for="setting-html-dark">Mails HTML en thème sombre</label>
                  <select id="setting-html-dark" v-model="htmlDarkMode" class="form-input" data-setting-html-dark>
                    <option value="auto">Automatique : fond clair pour les mails colorés, sombre sinon</option>
                    <option value="dark">Toujours sombre (les couleurs des mails sont adaptées)</option>
                    <option value="light">Toujours sur fond clair</option>
                  </select>
                </div>
                <label class="md:col-span-2 flex items-center gap-2 text-sm text-gray-700 dark:text-zinc-300" data-setting-signature-position>
                  <input v-model="signatureBelowQuote" type="checkbox" />
                  Dans les réponses, placer la signature sous la citation
                  <span class="text-xs text-gray-500 dark:text-zinc-400">(par défaut : au-dessus, juste après votre texte)</span>
                </label>
                <div class="md:col-span-2" data-setting-drafts-age>
                  <label class="flex flex-wrap items-center gap-2 text-sm text-gray-700 dark:text-zinc-300">
                    Mettre à la corbeille les brouillons non modifiés depuis
                    <input v-model.number="localConfig.drafts_max_age_days" type="number" min="1" max="3650" placeholder="jamais"
                      class="w-20 px-2 py-1 rounded border border-gray-300 bg-white dark:bg-zinc-800 dark:border-zinc-700" data-setting-drafts-age-input />
                    jours
                  </label>
                  <p class="mt-1 text-xs text-gray-500 dark:text-zinc-400">Vide : jamais. Au démarrage puis une fois par jour ; un brouillon ouvert n'est pas touché. Ils restent récupérables depuis la corbeille.</p>
                </div>
                <div class="md:col-span-2">
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1" for="setting-contacts-dir">Dossier des contacts (vCard)</label>
                  <input id="setting-contacts-dir" v-model="localConfig.contacts_dir" type="text" class="form-input" data-setting-contacts-dir
                    placeholder="~/.local/share/notmuchtauri/contacts" />
                  <p class="mt-1 text-xs text-gray-500 dark:text-zinc-400">Un fichier .vcf par contact. Indiquez un carnet vdirsyncer ou khard pour le synchroniser en CardDAV.</p>
                </div>
                <fieldset class="md:col-span-2 border border-gray-200 dark:border-zinc-700 rounded-md p-3 space-y-2" data-setting-ldap>
                  <legend class="px-1 text-sm font-medium text-gray-700 dark:text-zinc-300">Annuaire LDAP</legend>
                  <label class="flex items-center gap-2 text-sm text-gray-700 dark:text-zinc-300">
                    <input v-model="ldap.enabled" type="checkbox" data-ldap-enabled />
                    Chercher aussi dans un annuaire LDAP (complétion et onglet Contacts)
                  </label>
                  <div class="grid grid-cols-1 md:grid-cols-2 gap-2">
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">URL
                      <input v-model="ldap.url" type="text" class="form-input" placeholder="ldaps://annuaire.exemple.fr" data-ldap-url />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">Base de recherche (base DN)
                      <input v-model="ldap.base_dn" type="text" class="form-input" placeholder="ou=people,dc=exemple,dc=fr" data-ldap-base />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">DN de connexion (vide : anonyme)
                      <input v-model="ldap.bind_dn" type="text" class="form-input" autocomplete="off" data-ldap-bind-dn />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">Mot de passe
                      <input v-model="ldap.bind_password" type="password" class="form-input disabled:opacity-50" autocomplete="new-password"
                        :disabled="!!ldap.bind_password_command.trim()" :placeholder="ldap.bind_password_command.trim() ? 'donné par la commande' : ''" data-ldap-password />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400 md:col-span-2">Ou commande qui affiche le mot de passe (comme PassCmd de mbsync)
                      <input v-model="ldap.bind_password_command" type="text" class="form-input font-mono text-xs" autocomplete="off"
                        placeholder="gpg2 -q --for-your-eyes-only --no-tty -d ~/mail/annuaire.gpg" data-ldap-password-command />
                    </label>
                  </div>
                  <label class="block text-xs text-gray-600 dark:text-zinc-400">Filtre ({q} = texte saisi, échappé ; vide : filtre par défaut)
                    <input v-model="ldap.filter" type="text" class="form-input font-mono text-xs" :placeholder="LDAP_DEFAULT_FILTER" data-ldap-filter />
                  </label>
                  <label v-if="ldap.url.trim().toLowerCase().startsWith('ldap://')" class="flex items-center gap-2 text-xs text-gray-600 dark:text-zinc-400">
                    <input v-model="ldap.starttls" type="checkbox" data-ldap-starttls />
                    Chiffrer avec StartTLS (à ne décocher que pour un annuaire local de test)
                  </label>
                  <div class="flex items-center gap-2">
                    <button type="button" class="px-2 py-1 text-xs rounded border border-gray-300 hover:bg-gray-100 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:text-zinc-200 disabled:opacity-50"
                      :disabled="ldapTesting || !ldap.url.trim()" data-ldap-test @click="testLdap">
                      {{ ldapTesting ? 'Test…' : 'Tester la connexion' }}
                    </button>
                    <span v-if="ldapResult" class="text-xs" :class="ldapResult.ok ? 'text-green-700 dark:text-green-400' : 'text-red-600 dark:text-red-400'" data-ldap-result>{{ ldapResult.text }}</span>
                  </div>
                  <p class="text-xs text-gray-500 dark:text-zinc-400">Le mot de passe est enregistré dans config.json (lisible par vous seul), sauf avec une commande : il est alors demandé à la commande et gardé en mémoire pendant la session.</p>
                </fieldset>
                <fieldset class="md:col-span-2 border border-gray-200 dark:border-zinc-700 rounded-md p-3 space-y-2" data-setting-carddav>
                  <legend class="px-1 text-sm font-medium text-gray-700 dark:text-zinc-300">Synchronisation CardDAV</legend>
                  <label class="flex items-center gap-2 text-sm text-gray-700 dark:text-zinc-300">
                    <input v-model="carddav.enabled" type="checkbox" data-carddav-enabled />
                    Synchroniser les contacts avec un serveur CardDAV (Nextcloud, SOGo, Fastmail, Radicale…)
                  </label>
                  <div class="grid grid-cols-1 md:grid-cols-3 gap-2">
                    <label class="block text-xs text-gray-600 dark:text-zinc-400 md:col-span-3">Adresse du serveur
                      <input v-model="carddav.url" type="text" class="form-input" placeholder="https://cloud.exemple.fr" data-carddav-url />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">Identifiant
                      <input v-model="carddav.username" type="text" class="form-input" autocomplete="off" data-carddav-user />
                    </label>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400">Mot de passe (d'application de préférence)
                      <input v-model="carddav.password" type="password" class="form-input disabled:opacity-50" autocomplete="new-password"
                        :disabled="!!carddav.password_command.trim()" :placeholder="carddav.password_command.trim() ? 'donné par la commande' : ''" data-carddav-password />
                    </label>
                    <div class="flex items-end">
                      <button type="button" class="px-2 py-1.5 text-xs rounded border border-gray-300 hover:bg-gray-100 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:text-zinc-200 disabled:opacity-50"
                        :disabled="carddavDiscovering || !carddav.url.trim()" data-carddav-discover @click="discoverCardDav">
                        {{ carddavDiscovering ? 'Recherche…' : 'Découvrir les carnets' }}
                      </button>
                    </div>
                    <label class="block text-xs text-gray-600 dark:text-zinc-400 md:col-span-3">Ou commande qui affiche le mot de passe (comme PassCmd de mbsync)
                      <input v-model="carddav.password_command" type="text" class="form-input font-mono text-xs" autocomplete="off"
                        placeholder="gpg2 -q --for-your-eyes-only --no-tty -d ~/mail/zimbra.gpg" data-carddav-password-command />
                    </label>
                  </div>
                  <label v-if="carddavBooks.length || carddav.addressbook_url" class="block text-xs text-gray-600 dark:text-zinc-400">Carnet synchronisé
                    <select v-model="carddav.addressbook_url" class="form-input" data-carddav-book>
                      <option v-if="carddav.addressbook_url && !carddavBooks.some(b => b.url === carddav.addressbook_url)" :value="carddav.addressbook_url">{{ carddav.addressbook_url }}</option>
                      <option v-for="b in carddavBooks" :key="b.url" :value="b.url">{{ b.name }} ({{ b.url }})</option>
                    </select>
                  </label>
                  <p v-if="carddav.enabled && !carddav.addressbook_url" class="text-xs text-amber-700 dark:text-amber-400">Cliquez sur « Découvrir les carnets » pour choisir le carnet à synchroniser.</p>
                  <p v-if="carddavMessage" class="text-xs" :class="carddavMessage.ok ? 'text-green-700 dark:text-green-400' : 'text-red-600 dark:text-red-400'" data-carddav-message>{{ carddavMessage.text }}</p>
                  <p class="text-xs text-gray-500 dark:text-zinc-400">
                    Synchronisation au démarrage puis toutes les 15 minutes, dans les deux sens. Une fiche modifiée des deux côtés garde la version du serveur ;
                    la vôtre est copiée dans le sous-dossier « conflicts » du dossier des contacts. HTTPS obligatoire. Le mot de passe est enregistré dans config.json (lisible par vous seul), sauf avec une commande : il est alors demandé à la commande et gardé en mémoire pendant la session.
                  </p>
                </fieldset>
                <div class="md:col-span-2" data-setting-remote-images>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1" for="setting-remote-images">Images distantes des mails</label>
                  <select id="setting-remote-images" v-model="remoteImages" class="form-input">
                    <option value="block">Bloquées : affichées sur demande ou pour les expéditeurs de confiance</option>
                    <option value="allow">Toujours chargées</option>
                  </select>
                  <p class="mt-1 text-xs text-gray-600 dark:text-zinc-400">Les charger prévient l'expéditeur que le message a été ouvert (pixels de suivi) et lui donne votre adresse IP.</p>
                  <div v-if="trustedSenders.length" class="mt-2" data-trusted-senders>
                    <p class="text-xs font-medium text-gray-700 dark:text-zinc-300 mb-1">Expéditeurs de confiance</p>
                    <ul class="flex flex-wrap gap-1.5">
                      <li v-for="sender in trustedSenders" :key="sender"
                        class="flex items-center gap-1 pl-2 pr-1 py-0.5 text-xs rounded-full bg-gray-100 text-gray-700 dark:bg-zinc-800 dark:text-zinc-300">
                        {{ sender }}
                        <button type="button" class="px-1 rounded-full hover:bg-gray-300 dark:hover:bg-zinc-600"
                          :aria-label="`Ne plus charger les images de ${sender}`"
                          @click="trustedSenders = trustedSenders.filter(s => s !== sender)">×</button>
                      </li>
                    </ul>
                  </div>
                </div>
              </div>
            </section>

            <!-- Section : Paramètres IA (LLM) -->
            <section>
              <h3 class="text-sm font-semibold text-gray-500 uppercase tracking-wider mb-4 border-b pb-2 dark:border-zinc-800 dark:text-zinc-400">Intelligence Artificielle (LLM)</h3>
              <div class="grid grid-cols-1 md:grid-cols-2 gap-4" v-if="localConfig.llm">
                <div class="md:col-span-2">
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">URL de l'API</label>
                  <input v-model="localConfig.llm.api_url" type="text" placeholder="https://api.openai.com/v1/chat/completions" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Modèle</label>
                  <input v-model="localConfig.llm.model" type="text" placeholder="gpt-4o / mistral-large" class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Clé API (Bearer)</label>
                  <input v-model="localConfig.llm.api_key" type="password" placeholder="sk-..." class="form-input" />
                </div>
                <div>
                  <label class="block text-sm font-medium text-gray-700 dark:text-zinc-300 mb-1">Langue de traduction</label>
                  <input v-model="localConfig.translate_language" type="text" placeholder="français" maxlength="40"
                    class="form-input" data-setting-translate-language />
                </div>
              </div>
            </section>

            <!-- Section : Raccourcis Texte -->
            <section>
              <div class="flex justify-between items-center mb-4 border-b pb-2 dark:border-zinc-800">
                <h3 class="text-sm font-semibold text-gray-500 uppercase tracking-wider dark:text-zinc-400">Raccourcis Texte</h3>
                <button @click="addShortcut" class="text-xs flex items-center text-blue-600 hover:text-blue-700 bg-blue-50 px-2 py-1 rounded transition-colors dark:text-blue-400 dark:bg-blue-900/30">
                  <svg class="w-4 h-4 mr-1" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" /></svg>
                  Ajouter un raccourci
                </button>
              </div>

              <div v-if="!localConfig.shortcuts || localConfig.shortcuts.length === 0" class="text-sm text-gray-500 italic dark:text-zinc-400">
                Aucun raccourci configuré.
              </div>

              <div class="space-y-3">
                <div 
                  v-for="(shortcut, index) in localConfig.shortcuts" 
                  :key="'shortcut-' + index" 
                  class="flex items-start gap-3 p-3 bg-gray-50 dark:bg-zinc-800/50 border border-gray-200 dark:border-zinc-700 rounded-lg relative group"
                >
                  <div class="w-1/3">
                    <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Raccourci</label>
                    <input v-model="shortcut.shortcut" type="text" placeholder="ex: !bonjour" class="form-input text-sm py-1.5" />
                  </div>
                  <div class="flex-1">
                    <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Texte de remplacement</label>
                    <textarea v-model="shortcut.text" rows="2" placeholder="Bonjour,\n\nSuite à notre échange..." class="form-input text-sm py-1.5 resize-none"></textarea>
                  </div>
                  <button 
                    @click="removeShortcut(index)"
                    class="mt-5 text-gray-500 hover:text-red-500 p-1 rounded transition-colors dark:text-zinc-400"
                    title="Supprimer ce raccourci"
                  >
                    <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
                    </svg>
                  </button>
                </div>
              </div>
            </section>

            <!-- Section : Règles de tri -->
            <TagRulesEditor v-model="ruleDrafts" />

            <!-- Section : Comptes Email -->
            <section>
              <div class="flex justify-between items-center mb-4 border-b pb-2 dark:border-zinc-800">
                <h3 class="text-sm font-semibold text-gray-500 uppercase tracking-wider dark:text-zinc-400">Comptes configurés</h3>
                <button @click="addAccount" class="text-xs flex items-center text-blue-600 hover:text-blue-700 bg-blue-50 px-2 py-1 rounded transition-colors dark:text-blue-400 dark:bg-blue-900/30">
                  <svg class="w-4 h-4 mr-1" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 4v16m8-8H4" /></svg>
                  Ajouter un compte
                </button>
              </div>

              <div v-if="!localConfig.accounts || localConfig.accounts.length === 0" class="text-sm text-gray-500 italic dark:text-zinc-400">
                Aucun compte configuré.
              </div>

              <div class="space-y-4">
                <div 
                  v-for="(acc, index) in localConfig.accounts" 
                  :key="'account-' + index" 
                  class="p-4 bg-gray-50 dark:bg-zinc-800/50 border border-gray-200 dark:border-zinc-700 rounded-lg relative group"
                >
                  <button 
                    @click="removeAccount(index)"
                    class="absolute top-2 right-2 text-gray-500 hover:text-red-500 p-1 rounded transition-colors dark:text-zinc-400"
                    title="Supprimer ce compte"
                  >
                    <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                      <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16" />
                    </svg>
                  </button>

                  <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 pr-6">
                    <div>
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Identifiant unique (ID)</label>
                      <input v-model="acc.id" type="text" placeholder="ex: perso, travail..." class="form-input text-sm py-1.5" />
                    </div>
                    <div>
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Label d'affichage</label>
                      <input v-model="acc.label" type="text" placeholder="ex: Boîte Personnelle" class="form-input text-sm py-1.5" />
                    </div>
                    <div>
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Adresse Email</label>
                      <input v-model="acc.email" type="email" placeholder="nom@domaine.com" class="form-input text-sm py-1.5" />
                    </div>
                    <div>
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Dossier d'envoi (Optionnel)</label>
                      <input v-model="acc.sent_folder" type="text" placeholder="ex: Sent" class="form-input text-sm py-1.5" />
                    </div>
                    <div>
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Dossier des brouillons (Optionnel)</label>
                      <input v-model="acc.drafts_folder" type="text" :placeholder="`ex: ${draftsFolderOf({ ...acc, drafts_folder: undefined }, localConfig.default_sent_folder)}`"
                        class="form-input text-sm py-1.5" data-account-drafts-folder />
                    </div>
                    <div class="sm:col-span-2">
                      <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Signature (Optionnel)</label>
                      <textarea v-model="acc.signature" rows="3" placeholder="Prénom Nom&#10;Fonction — Organisation&#10;+33 1 23 45 67 89"
                        class="form-input text-sm py-1.5 font-mono" data-account-signature></textarea>
                    </div>
                  </div>
                </div>
              </div>
            </section>
          </div>

          <!-- Footer -->
          <div class="px-6 py-4 border-t border-gray-200 dark:border-zinc-800 bg-gray-50 dark:bg-zinc-950 flex justify-end space-x-3">
            <button 
              @click="closeModal"
              class="px-4 py-2 text-sm font-medium text-gray-700 bg-white border border-gray-300 hover:bg-gray-50 rounded-lg transition-colors focus:outline-none dark:text-zinc-300 dark:bg-zinc-900 dark:border-zinc-700 dark:hover:bg-zinc-800"
              :disabled="isSaving"
            >
              Annuler
            </button>
            <button 
              @click="saveConfig"
              class="flex items-center px-4 py-2 text-sm font-medium text-white bg-blue-600 hover:bg-blue-700 rounded-lg shadow-sm transition-colors focus:outline-none"
              :disabled="isSaving"
            >
              <svg v-if="isSaving" class="animate-spin -ml-1 mr-2 h-4 w-4 text-white" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24">
                <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"></path>
              </svg>
              {{ isSaving ? 'Sauvegarde...' : 'Enregistrer' }}
            </button>
          </div>

        </div>
      </div>
    </Teleport>
  </div>
</template> 

<script setup lang="ts">
import { ref, PropType } from 'vue';
import { invoke } from '@tauri-apps/api/core'; // Ou '@tauri-apps/api/tauri' selon la v1 ou v2
import type { AppConfig, CardDavAddressBook, CardDavConfig, HtmlDarkPref, LdapConfig, RemoteImagesPref } from '../types';
import TagRulesEditor from './TagRulesEditor.vue';
import { density } from '../composables/useUiPrefs';
import { isBlank, toDraft, toRule, type RuleDraft } from '../utils/tagRules';
import { draftsFolderOf } from '../utils/drafts';


const props = defineProps({
  config: {
    type: Object as PropType<AppConfig>,
    required: true
  }
});

const emit = defineEmits<{
  (e: 'config-saved', newConfig: AppConfig): void
}>();

const isOpen = ref(false);
const isSaving = ref(false);
const ruleDrafts = ref<RuleDraft[]>([]);
const notificationsEnabled = ref(true);
const htmlDarkMode = ref<HtmlDarkPref>('auto');
const remoteImages = ref<RemoteImagesPref>('block');
const signatureBelowQuote = ref(false);

// --- Annuaire LDAP ---
const LDAP_DEFAULT_FILTER = '(&(mail=*)(|(cn=*{q}*)(displayName=*{q}*)(givenName={q}*)(sn={q}*)(mail={q}*)))';
interface LdapForm { enabled: boolean; url: string; base_dn: string; bind_dn: string; bind_password: string; bind_password_command: string; filter: string; starttls: boolean }
const ldap = ref<LdapForm>({ enabled: false, url: '', base_dn: '', bind_dn: '', bind_password: '', bind_password_command: '', filter: '', starttls: true });
const ldapTesting = ref(false);
const ldapResult = ref<{ ok: boolean; text: string } | null>(null);
function ldapPayload(): LdapConfig | undefined {
  const f = ldap.value;
  if (!f.url.trim() && !f.base_dn.trim()) return undefined;
  return {
    enabled: f.enabled || undefined,
    url: f.url.trim(),
    base_dn: f.base_dn.trim(),
    bind_dn: f.bind_dn.trim() || undefined,
    // Avec une commande, aucun mot de passe n'est enregistré.
    bind_password: f.bind_dn.trim() && f.bind_password && !f.bind_password_command.trim() ? f.bind_password : undefined,
    bind_password_command: f.bind_dn.trim() && f.bind_password_command.trim() ? f.bind_password_command.trim() : undefined,
    filter: f.filter.trim() || undefined,
    starttls: f.starttls ? undefined : false,
  };
}
// --- Synchronisation CardDAV ---
const carddav = ref({ enabled: false, url: '', username: '', password: '', password_command: '', addressbook_url: '' });
const carddavBooks = ref<CardDavAddressBook[]>([]);
const carddavDiscovering = ref(false);
const carddavMessage = ref<{ ok: boolean; text: string } | null>(null);
function carddavPayload(): CardDavConfig | undefined {
  const f = carddav.value;
  if (!f.url.trim()) return undefined;
  return {
    enabled: f.enabled || undefined,
    url: f.url.trim(),
    username: f.username.trim(),
    // Avec une commande, aucun mot de passe n'est enregistré.
    password: f.password_command.trim() ? undefined : f.password || undefined,
    password_command: f.password_command.trim() || undefined,
    addressbook_url: f.addressbook_url || undefined,
  };
}
async function discoverCardDav() {
  carddavDiscovering.value = true;
  carddavMessage.value = null;
  try {
    const books = await invoke<CardDavAddressBook[]>('carddav_discover', { config: carddavPayload() });
    carddavBooks.value = books;
    if (!books.some(b => b.url === carddav.value.addressbook_url)) carddav.value.addressbook_url = books[0]?.url ?? '';
    carddavMessage.value = { ok: true, text: books.length > 1 ? `${books.length} carnets trouvés.` : '1 carnet trouvé.' };
  } catch (e) {
    carddavMessage.value = { ok: false, text: String(e) };
  } finally {
    carddavDiscovering.value = false;
  }
}

async function testLdap() {
  ldapTesting.value = true;
  ldapResult.value = null;
  try {
    const text = await invoke<string>('ldap_test', { config: { ...ldapPayload(), enabled: true } });
    ldapResult.value = { ok: true, text };
  } catch (e) {
    ldapResult.value = { ok: false, text: String(e) };
  } finally {
    ldapTesting.value = false;
  }
}
const trustedSenders = ref<string[]>([]);

const localConfig = ref<AppConfig>({
  root_mail_dir:'',
  notmuch_config_path:'',
   mbsyncrc_path: '',
  msmtprc_path: '',
  limit: 1000,
  accounts: [],
  default_sent_folder: '',
  calendaremail: "",
  rmtmmail: "",
  lthostport: "http://localhost:8081",
  llm: {
    api_url: "https://ragarenn.eskemm-numerique.fr/sso/ch@t/api/chat/completions",
    api_key: "",
    model: "ilaas/gemma-4-31b"
  },
  shortcuts: []
});

// -- Méthodes de la Modale --

const openModal = () => {
  // Copie profonde de l'objet pour annuler proprement
  localConfig.value = JSON.parse(JSON.stringify(props.config));
  
  // S'assurer que les tableaux et sous-objets existent pour éviter les crashs
  if (!localConfig.value.accounts) localConfig.value.accounts = [];
  if (!localConfig.value.shortcuts) localConfig.value.shortcuts = [];
  ruleDrafts.value = (localConfig.value.rules ?? []).map(toDraft);
  notificationsEnabled.value = localConfig.value.notifications !== false;
  htmlDarkMode.value = localConfig.value.html_dark_mode ?? 'auto';
  remoteImages.value = localConfig.value.remote_images ?? 'block';
  signatureBelowQuote.value = localConfig.value.signature_below_quote === true;
  const l = localConfig.value.ldap;
  ldap.value = {
    enabled: l?.enabled === true, url: l?.url ?? '', base_dn: l?.base_dn ?? '', bind_dn: l?.bind_dn ?? '',
    bind_password: l?.bind_password ?? '', bind_password_command: l?.bind_password_command ?? '', filter: l?.filter ?? '', starttls: l?.starttls !== false,
  };
  ldapResult.value = null;
  const c = localConfig.value.carddav;
  carddav.value = {
    enabled: c?.enabled === true, url: c?.url ?? '', username: c?.username ?? '',
    password: c?.password ?? '', password_command: c?.password_command ?? '', addressbook_url: c?.addressbook_url ?? '',
  };
  carddavBooks.value = [];
  carddavMessage.value = null;
  trustedSenders.value = [...(localConfig.value.trusted_image_senders ?? [])];
  if (!localConfig.value.llm) {
    localConfig.value.llm = { api_url: "", api_key: "", model: "" };
  }

  isOpen.value = true;
};

const closeModal = () => {
  isOpen.value = false;
};

// -- Gestion des raccourcis dynamiques --
const addShortcut = () => {
  if (!localConfig.value.shortcuts) localConfig.value.shortcuts = [];
  localConfig.value.shortcuts.push({
    shortcut: '',
    text: ''
  });
};

const removeShortcut = (index: number) => {
  if (localConfig.value.shortcuts) {
    localConfig.value.shortcuts.splice(index, 1);
  }
};

// -- Gestion des comptes dynamiques --
const addAccount = () => {
  if (!localConfig.value.accounts) localConfig.value.accounts = [];
  localConfig.value.accounts.push({
    id: crypto.randomUUID(), 
    label: '',
    email: '',
    sent_folder: undefined,
    is_default:false
  });
};

const removeAccount = (index: number) => {
  if (localConfig.value.accounts) {
    localConfig.value.accounts.splice(index, 1);
  }
};

// -- Sauvegarde --
const saveConfig = async () => {
  try {
    isSaving.value = true;

    // Assainissement des données avant envoi à Rust
    const payloadToSave: AppConfig = {
      mbsyncrc_path: localConfig.value.mbsyncrc_path || '',
      msmtprc_path: localConfig.value.msmtprc_path || '',
      root_mail_dir: localConfig.value.root_mail_dir || '',
      notmuch_config_path: localConfig.value.notmuch_config_path || '',

      limit: localConfig.value.limit || 1000,
      default_sent_folder: localConfig.value.default_sent_folder || 'Sent',
      calendaremail: localConfig.value.calendaremail || '',
      
      // On convertit les chaînes vides "" en undefined pour respecter Option<String> en Rust
      rmtmmail: localConfig.value.rmtmmail || undefined,
      lthostport: localConfig.value.lthostport || undefined,

      llm: localConfig.value.llm,

      accounts: localConfig.value.accounts?.map(acc => ({
        ...acc,
        id: acc.id.trim(),
        sent_folder: acc.sent_folder || undefined,
        drafts_folder: acc.drafts_folder?.trim() || undefined,
        signature: acc.signature?.replace(/\s+$/, '') || undefined
      })) || [],
      
      shortcuts: localConfig.value.shortcuts?.map(short => ({
        ...short,
        shortcut: short.shortcut.trim()
      })) || [],

      rules: ruleDrafts.value.filter(d => !isBlank(d)).map(toRule),
      notifications: notificationsEnabled.value,
      html_dark_mode: htmlDarkMode.value === 'auto' ? undefined : htmlDarkMode.value,
      remote_images: remoteImages.value === 'block' ? undefined : remoteImages.value,
      signature_below_quote: signatureBelowQuote.value || undefined,
      contacts_dir: localConfig.value.contacts_dir?.trim() || undefined,
      drafts_max_age_days: Number.isInteger(localConfig.value.drafts_max_age_days) && localConfig.value.drafts_max_age_days! >= 1
        ? localConfig.value.drafts_max_age_days : undefined,
      ldap: ldapPayload(),
      carddav: carddavPayload(),
      trusted_image_senders: trustedSenders.value,
      translate_language: localConfig.value.translate_language?.trim() || undefined,
    };

    // Appel à la commande backend Rust
    await invoke('save_config', { config: payloadToSave });

    emit('config-saved', payloadToSave);
    closeModal();
  } catch (error) {
    console.error("Erreur lors de la sauvegarde de la configuration :", error);
    alert("Impossible d'enregistrer la configuration : " + error);
  } finally {
    isSaving.value = false;
  }
};
</script>

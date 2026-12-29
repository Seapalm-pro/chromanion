  function renderBookmarkAndPasswordModal(card, header, addMenuRow) {
    if (activeModal.type === "bookmark_edit" || activeModal.type === "bookmark_add") {
      const isAdd = activeModal.type === "bookmark_add";
      const norm = (u) => String(u || "").trim().replace(/\/$/, "").toLowerCase();
      let resolvedId = activeModal.id ?? null;
      if (!isAdd && resolvedId == null && activeModal.matchUrl) {
        const found = (state.bookmarks || []).find(b => norm(b.url) === norm(activeModal.matchUrl));
        if (found) {
          resolvedId = found.id;
          activeModal.id = found.id;
        }
      }

      card.appendChild(header(isAdd ? "Nouveau favori" : (activeModal.isNew ? "Favori enregistré" : "Modifier le favori")));

      const titleDiv = document.createElement("div");
      titleDiv.innerHTML = `<span class="field-label">Nom</span>`;
      const titleInput = document.createElement("input");
      titleInput.className = "text-input";
      titleInput.placeholder = "Titre du favori";
      titleInput.value = activeModal.draftTitle || "";
      titleInput.addEventListener("input", () => { activeModal.draftTitle = titleInput.value; });
      titleDiv.appendChild(titleInput);
      card.appendChild(titleDiv);

      const urlDiv = document.createElement("div");
      urlDiv.innerHTML = `<span class="field-label">Adresse (URL)</span>`;
      const urlInput = document.createElement("input");
      urlInput.className = "text-input";
      urlInput.placeholder = "https://exemple.com";
      urlInput.value = activeModal.draftUrl || "";
      urlInput.addEventListener("input", () => { activeModal.draftUrl = urlInput.value; });
      urlDiv.appendChild(urlInput);
      card.appendChild(urlDiv);

      const folderDiv = document.createElement("div");
      folderDiv.innerHTML = `<span class="field-label">Dossier</span>`;
      const existingFolders = Array.from(new Set([
        "Barre de favoris",
        "Autres favoris",
        ...(state.bookmark_folders || []),
        ...(state.bookmarks || []).map(b => b.folder).filter(Boolean),
      ]));
      const folderChips = document.createElement("div");
      folderChips.className = "chip-row";
      folderChips.style.marginBottom = "8px";
      existingFolders.forEach(f => {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "chip-btn" + ((activeModal.draftFolder || "Barre de favoris") === f ? " active" : "");
        chip.innerHTML = `${iconSvg("folder", "icon-xs")}<span>${escapeHtml(f)}</span>`;
        chip.addEventListener("click", () => {
          activeModal.draftFolder = f;
          renderModal();
        });
        folderChips.appendChild(chip);
      });
      const folderInput = document.createElement("input");
      folderInput.className = "text-input";
      folderInput.placeholder = "Nom du dossier";
      folderInput.value = activeModal.draftFolder || "Barre de favoris";
      folderInput.addEventListener("input", () => { activeModal.draftFolder = folderInput.value; });
      folderDiv.append(folderChips, folderInput);
      card.appendChild(folderDiv);

      const foot = document.createElement("div");
      foot.className = "modal-footer";

      if (!isAdd) {
        const rm = document.createElement("button");
        rm.className = "btn-danger";
        rm.style.marginRight = "auto";
        rm.textContent = "Supprimer";
        rm.addEventListener("click", () => {
          if (resolvedId != null) {
            send({ cmd: "remove_bookmark", id: resolvedId });
          } else if (activeModal.draftUrl) {
            send({ cmd: "remove_bookmark_by_url", url: activeModal.draftUrl });
          }
          closeModal();
        });
        foot.appendChild(rm);
      }

      const cancel = document.createElement("button");
      cancel.className = "btn-secondary";
      cancel.textContent = "Fermer";
      cancel.addEventListener("click", closeModal);

      const save = document.createElement("button");
      save.className = "btn-primary";
      save.textContent = "Enregistrer";
      const doSave = () => {
        const u = (activeModal.draftUrl || "").trim();
        if (!u) return;
        const normalizedUrl = /^(https?:\/\/|file:\/\/)/i.test(u) ? u : `https://${u}`;
        const t = (activeModal.draftTitle || "").trim() || normalizedUrl;
        const f = (activeModal.draftFolder || "").trim() || "Barre de favoris";
        if (!isAdd && resolvedId != null) {
          send({ cmd: "update_bookmark", id: resolvedId, title: t, url: normalizedUrl, folder: f });
        } else {
          send({ cmd: "add_bookmark", url: normalizedUrl, title: t, folder: f });
        }
        closeModal();
      };
      save.addEventListener("click", doSave);
      titleInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      urlInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      folderInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });

      foot.append(cancel, save);
      card.appendChild(foot);
      setTimeout(() => { titleInput.focus(); titleInput.select(); }, 0);
    } else if (activeModal.type === "pw_editor") {
      const isEdit = !!activeModal.isEdit;
      card.innerHTML = `<div class="modal-head"><div class="modal-title">${isEdit ? "Modifier l'identifiant" : "Nouvel identifiant"}</div></div>`;

      const urlDiv = document.createElement("div");
      urlDiv.className = "form-field";
      urlDiv.innerHTML = `<label class="form-label">Site ou URL</label>`;
      const urlInput = document.createElement("input");
      urlInput.className = "text-input";
      urlInput.placeholder = "https://exemple.com";
      urlInput.value = activeModal.draftUrl || "";
      urlInput.addEventListener("input", () => { activeModal.draftUrl = urlInput.value; });
      urlDiv.appendChild(urlInput);

      const titleDiv = document.createElement("div");
      titleDiv.className = "form-field";
      titleDiv.innerHTML = `<label class="form-label">Nom du site (optionnel)</label>`;
      const titleInput = document.createElement("input");
      titleInput.className = "text-input";
      titleInput.placeholder = "ex. GitHub";
      titleInput.value = activeModal.draftTitle || "";
      titleInput.addEventListener("input", () => { activeModal.draftTitle = titleInput.value; });
      titleDiv.appendChild(titleInput);

      const userDiv = document.createElement("div");
      userDiv.className = "form-field";
      userDiv.innerHTML = `<label class="form-label">Identifiant ou e-mail</label>`;
      const userInput = document.createElement("input");
      userInput.className = "text-input";
      userInput.placeholder = "nom@exemple.com";
      userInput.value = activeModal.draftUsername || "";
      userInput.addEventListener("input", () => { activeModal.draftUsername = userInput.value; });
      userDiv.appendChild(userInput);

      const pwDiv = document.createElement("div");
      pwDiv.className = "form-field";
      pwDiv.innerHTML = `<label class="form-label">${isEdit ? "Mot de passe (laisser vide pour conserver l'actuel)" : "Mot de passe"}</label>`;
      const pwRow = document.createElement("div");
      pwRow.className = "pw-input-row";
      const pwInput = document.createElement("input");
      pwInput.id = "pw-editor-secret-input";
      pwInput.className = "text-input";
      pwInput.type = activeModal.showPassword ? "text" : "password";
      pwInput.autocomplete = "new-password";
      pwInput.placeholder = isEdit ? "••••••••••••" : "Mot de passe";
      pwInput.value = activeModal.draftPassword || "";

      const meterWrap = document.createElement("div");
      meterWrap.className = "pw-strength-meter";
      const updateMeter = () => {
        const st = estimateClientPasswordStrength(pwInput.value);
        if (st.level === "none") {
          meterWrap.innerHTML = "";
          return;
        }
        const segs = [0, 1, 2].map(i => `<span class="pw-strength-seg${i < st.bars ? " " + st.level : ""}"></span>`).join("");
        meterWrap.innerHTML = `<div class="pw-strength-bars">${segs}</div><span style="font-size:11px;color:var(--text-muted);">${st.label} · ${pwInput.value.length} car.</span>`;
      };
      pwInput.addEventListener("input", () => {
        activeModal.draftPassword = pwInput.value;
        updateMeter();
      });

      const eyeBtn = document.createElement("button");
      eyeBtn.type = "button";
      eyeBtn.className = "icon-btn";
      eyeBtn.innerHTML = iconSvg(activeModal.showPassword ? "eyeOff" : "eye", "icon-sm");
      eyeBtn.title = activeModal.showPassword ? "Masquer" : "Afficher";
      eyeBtn.addEventListener("click", () => {
        if (isEdit && !activeModal.loadedExistingPassword && !pwInput.value) {
          activeModal.showPassword = true;
          send({ cmd: "reveal_password", id: activeModal.entryId, action: "edit" });
          return;
        }
        activeModal.showPassword = !activeModal.showPassword;
        pwInput.type = activeModal.showPassword ? "text" : "password";
        eyeBtn.innerHTML = iconSvg(activeModal.showPassword ? "eyeOff" : "eye", "icon-sm");
      });

      const genBtn = document.createElement("button");
      genBtn.type = "button";
      genBtn.className = "btn-secondary btn-sm";
      genBtn.innerHTML = `${iconSvg("sparkle", "icon-xs")}<span>Générer</span>`;
      genBtn.title = "Générer un mot de passe robuste (CSPRNG)";
      genBtn.addEventListener("click", () => {
        activeModal.showPassword = true;
        pwInput.type = "text";
        eyeBtn.innerHTML = iconSvg("eyeOff", "icon-sm");
        send({ cmd: "generate_password", length: 20, uppercase: true, lowercase: true, digits: true, symbols: true });
      });

      pwRow.append(pwInput, eyeBtn, genBtn);
      pwDiv.append(pwRow, meterWrap);
      updateMeter();

      const notesDiv = document.createElement("div");
      notesDiv.className = "form-field";
      notesDiv.innerHTML = `<label class="form-label">Notes (optionnel)</label>`;
      const notesInput = document.createElement("input");
      notesInput.className = "text-input";
      notesInput.placeholder = "Informations complémentaires…";
      notesInput.value = activeModal.draftNotes || "";
      notesInput.addEventListener("input", () => { activeModal.draftNotes = notesInput.value; });
      notesDiv.appendChild(notesInput);

      const errEl = document.createElement("div");
      errEl.style.cssText = "font-size:11.5px;color:var(--ws-red);min-height:14px;";

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      if (isEdit) {
        const rm = document.createElement("button");
        rm.type = "button";
        rm.className = "btn-danger";
        rm.style.marginRight = "auto";
        rm.textContent = "Supprimer";
        rm.addEventListener("click", () => {
          send({ cmd: "delete_password", id: activeModal.entryId });
          closeModal();
        });
        foot.appendChild(rm);
      }

      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);

      const save = document.createElement("button");
      save.type = "button";
      save.className = "btn-primary";
      save.textContent = isEdit ? "Enregistrer" : "Ajouter";
      const doSave = () => {
        const u = (activeModal.draftUrl || "").trim();
        const pw = activeModal.draftPassword || "";
        if (!u) { errEl.textContent = "Veuillez indiquer l'adresse ou le domaine du site."; return; }
        if (!isEdit && !pw) { errEl.textContent = "Veuillez saisir ou générer un mot de passe."; return; }
        if (isEdit) {
          send({
            cmd: "update_password",
            id: activeModal.entryId,
            url: u,
            title: (activeModal.draftTitle || "").trim(),
            username: (activeModal.draftUsername || "").trim(),
            password: pw ? pw : null,
            notes: (activeModal.draftNotes || "").trim(),
          });
        } else {
          send({
            cmd: "add_password",
            url: u,
            title: (activeModal.draftTitle || "").trim(),
            username: (activeModal.draftUsername || "").trim(),
            password: pw,
            notes: (activeModal.draftNotes || "").trim(),
          });
        }
        closeModal();
      };
      save.addEventListener("click", doSave);
      pwInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });
      notesInput.addEventListener("keydown", (e) => { if (e.key === "Enter") doSave(); });

      foot.append(cancel, save);
      card.append(urlDiv, titleDiv, userDiv, pwDiv, notesDiv, errEl, foot);
      setTimeout(() => { urlInput.focus(); if (!isEdit) urlInput.select(); }, 0);
    } else if (activeModal.type === "af_editor") {
      const isEdit = activeModal.profileId != null;
      card.innerHTML = `<div class="modal-head"><div class="modal-title">${isEdit ? "Modifier le profil de saisie auto" : "Nouveau profil de saisie auto"}</div></div>`;

      const mkField = (label, key, placeholder, type = "text") => {
        const d = document.createElement("div");
        d.className = "form-field";
        d.innerHTML = `<label class="form-label">${label}</label>`;
        const inp = document.createElement("input");
        inp.className = "text-input";
        inp.type = type;
        inp.placeholder = placeholder;
        inp.value = activeModal[key] || "";
        inp.addEventListener("input", () => { activeModal[key] = inp.value; });
        d.appendChild(inp);
        return { wrap: d, input: inp };
      };

      const fLabel = mkField("Nom du profil", "draftLabel", "ex. Personnel, Bureau");
      const fName = mkField("Nom complet", "draftFullName", "Prénom Nom");
      const fEmail = mkField("Adresse e-mail", "draftEmail", "nom@exemple.com", "email");
      const fPhone = mkField("Téléphone", "draftPhone", "+33 6 12 34 56 78", "tel");
      const fOrg = mkField("Entreprise / Organisation", "draftOrg", "Optionnel");
      const fStreet = mkField("Adresse postale", "draftStreet", "10 rue de la Paix");
      const fPostal = mkField("Code postal", "draftPostal", "75002");
      const fCity = mkField("Ville", "draftCity", "Paris");
      const fCountry = mkField("Pays", "draftCountry", "France");

      const row1 = document.createElement("div");
      row1.className = "pw-form-grid-2";
      row1.append(fLabel.wrap, fName.wrap);

      const row2 = document.createElement("div");
      row2.className = "pw-form-grid-2";
      row2.append(fEmail.wrap, fPhone.wrap);

      const row3 = document.createElement("div");
      row3.className = "pw-form-grid-2";
      row3.append(fPostal.wrap, fCity.wrap);

      const row4 = document.createElement("div");
      row4.className = "pw-form-grid-2";
      row4.append(fCountry.wrap, fOrg.wrap);

      const errEl = document.createElement("div");
      errEl.style.cssText = "font-size:11.5px;color:var(--ws-red);min-height:14px;";

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      if (isEdit) {
        const rm = document.createElement("button");
        rm.type = "button";
        rm.className = "btn-danger";
        rm.style.marginRight = "auto";
        rm.textContent = "Supprimer";
        rm.addEventListener("click", () => {
          send({ cmd: "delete_autofill_profile", id: activeModal.profileId });
          closeModal();
        });
        foot.appendChild(rm);
      }

      const cancel = document.createElement("button");
      cancel.type = "button";
      cancel.className = "btn-secondary";
      cancel.textContent = "Annuler";
      cancel.addEventListener("click", closeModal);

      const save = document.createElement("button");
      save.type = "button";
      save.className = "btn-primary";
      save.textContent = "Enregistrer";
      save.addEventListener("click", () => {
        if (!activeModal.draftFullName.trim() && !activeModal.draftEmail.trim() && !activeModal.draftPhone.trim() && !activeModal.draftStreet.trim()) {
          errEl.textContent = "Renseignez au moins un champ (nom, e-mail, téléphone ou adresse).";
          return;
        }
        const payload = {
          label: activeModal.draftLabel || "",
          full_name: activeModal.draftFullName || "",
          email: activeModal.draftEmail || "",
          phone: activeModal.draftPhone || "",
          organization: activeModal.draftOrg || "",
          street: activeModal.draftStreet || "",
          city: activeModal.draftCity || "",
          postal_code: activeModal.draftPostal || "",
          country: activeModal.draftCountry || "",
        };
        if (isEdit) {
          send({ cmd: "update_autofill_profile", id: activeModal.profileId, ...payload });
        } else {
          send({ cmd: "add_autofill_profile", ...payload });
        }
        closeModal();
      });

      foot.append(cancel, save);
      card.append(row1, row2, fStreet.wrap, row3, row4, errEl, foot);
      setTimeout(() => { fLabel.input.focus(); }, 0);
    } else if (activeModal.type === "save_password") {
      const pending = state.pending_password_save;
      if (!pending) { closeModal(); return; }
      card.innerHTML = `
        <div class="modal-head">
          <div class="modal-title">${pending.is_update ? "Mettre à jour le mot de passe ?" : "Enregistrer le mot de passe ?"}</div>
        </div>
        <div class="item-meta" style="margin-bottom:10px;">
          Site : <strong>${escapeHtml(pending.domain)}</strong> · chiffré localement via Windows DPAPI.
        </div>
      `;
      const userDiv = document.createElement("div");
      userDiv.className = "form-field";
      userDiv.innerHTML = `<label class="form-label">Identifiant</label>`;
      const userInput = document.createElement("input");
      userInput.className = "text-input";
      userInput.value = activeModal.draftUsername ?? pending.username ?? "";
      userInput.addEventListener("input", () => { activeModal.draftUsername = userInput.value; });
      userDiv.appendChild(userInput);

      const foot = document.createElement("div");
      foot.className = "modal-footer";

      const neverBtn = document.createElement("button");
      neverBtn.type = "button";
      neverBtn.className = "btn-ghost";
      neverBtn.style.marginRight = "auto";
      neverBtn.textContent = "Jamais pour ce site";
      neverBtn.addEventListener("click", () => {
        send({ cmd: "dismiss_pending_password", never_for_domain: true });
        closeModal();
      });

      const ignoreBtn = document.createElement("button");
      ignoreBtn.type = "button";
      ignoreBtn.className = "btn-secondary";
      ignoreBtn.textContent = "Ignorer";
      ignoreBtn.addEventListener("click", () => {
        send({ cmd: "dismiss_pending_password", never_for_domain: false });
        closeModal();
      });

      const saveBtn = document.createElement("button");
      saveBtn.type = "button";
      saveBtn.className = "btn-primary";
      saveBtn.textContent = pending.is_update ? "Mettre à jour" : "Enregistrer";
      saveBtn.addEventListener("click", () => {
        send({ cmd: "save_pending_password", username: (activeModal.draftUsername ?? pending.username ?? "").trim() || null });
        closeModal();
      });

      foot.append(neverBtn, ignoreBtn, saveBtn);
      card.append(userDiv, foot);
    } else if (activeModal.type === "quick_autofill") {
      const matches = Array.isArray(state.active_tab_password_matches) ? state.active_tab_password_matches : [];
      const profiles = Array.isArray(state.autofill_profiles) ? state.autofill_profiles : [];
      card.innerHTML = `<div class="modal-head"><div class="modal-title">Mots de passe &amp; Saisie automatique</div></div>`;

      const list = document.createElement("div");
      list.className = "menu-list";

      if (matches.length > 0) {
        const lbl = document.createElement("div");
        lbl.className = "menu-inline-head";
        lbl.textContent = "Identifiants pour ce site";
        list.appendChild(lbl);

        matches.forEach(m => {
          const row = document.createElement("div");
          row.className = "pref-row";
          row.style.padding = "7px 4px";
          const copy = document.createElement("div");
          copy.className = "pref-row-copy";
          copy.innerHTML = `<div class="pref-row-label">${escapeHtml(m.username || "(sans identifiant)")}</div><div class="pref-row-hint">${escapeHtml(m.title || m.domain)}</div>`;
          const btns = document.createElement("div");
          btns.style.cssText = "display:flex;gap:5px;";
          const fillBtn = document.createElement("button");
          fillBtn.type = "button";
          fillBtn.className = "btn-primary btn-sm";
          fillBtn.textContent = "Remplir";
          fillBtn.addEventListener("click", () => {
            closeModal();
            send({ cmd: "autofill_active_tab", password_id: m.id });
          });
          const cpBtn = document.createElement("button");
          cpBtn.type = "button";
          cpBtn.className = "btn-secondary btn-sm";
          cpBtn.textContent = "Copier";
          cpBtn.addEventListener("click", () => {
            send({ cmd: "reveal_password", id: m.id, action: "copy" });
            closeModal();
          });
          btns.append(fillBtn, cpBtn);
          row.append(copy, btns);
          list.appendChild(row);
        });
      }

      if (profiles.length > 0) {
        if (matches.length > 0) {
          const div = document.createElement("div");
          div.className = "ws-divider";
          list.appendChild(div);
        }
        const lbl = document.createElement("div");
        lbl.className = "menu-inline-head";
        lbl.textContent = "Remplir un formulaire avec un profil";
        list.appendChild(lbl);

        profiles.forEach(p => {
          const row = document.createElement("div");
          row.className = "pref-row";
          row.style.padding = "7px 4px";
          const copy = document.createElement("div");
          copy.className = "pref-row-copy";
          copy.innerHTML = `<div class="pref-row-label">${escapeHtml(p.label || p.full_name || "Profil")}</div><div class="pref-row-hint">${escapeHtml([p.full_name, p.email, p.city].filter(Boolean).join(" · "))}</div>`;
          const fillBtn = document.createElement("button");
          fillBtn.type = "button";
          fillBtn.className = "btn-secondary btn-sm";
          fillBtn.textContent = "Remplir";
          fillBtn.addEventListener("click", () => {
            closeModal();
            send({ cmd: "autofill_profile_active_tab", profile_id: p.id });
          });
          row.append(copy, fillBtn);
          list.appendChild(row);
        });
      }

      if (matches.length === 0 && profiles.length === 0) {
        const empty = document.createElement("div");
        empty.className = "pref-row-hint";
        empty.style.padding = "8px 4px";
        empty.textContent = "Aucun identifiant enregistré pour ce site.";
        list.appendChild(empty);
      }

      card.appendChild(list);

      const foot = document.createElement("div");
      foot.className = "modal-footer";
      const manageBtn = document.createElement("button");
      manageBtn.type = "button";
      manageBtn.className = "btn-secondary";
      manageBtn.style.marginRight = "auto";
      manageBtn.innerHTML = `${iconSvg("key", "icon-xs")}<span>Gérer les mots de passe</span>`;
      manageBtn.addEventListener("click", () => {
        closeModal();
        send({ cmd: "open_passwords" });
      });
      const closeBtn = document.createElement("button");
      closeBtn.type = "button";
      closeBtn.className = "btn-ghost";
      closeBtn.textContent = "Fermer";
      closeBtn.addEventListener("click", closeModal);
      foot.append(manageBtn, closeBtn);
      card.appendChild(foot);
    } else if (activeModal.type === "browser_pw_import") {
      card.style.maxWidth = "520px";
      const head = document.createElement("div");
      head.className = "modal-head";
      head.style.cssText = "display:flex;align-items:center;justify-content:space-between;gap:8px;";
      const title = document.createElement("div");
      title.className = "modal-title";
      title.textContent = "Importer les mots de passe d'un navigateur";
      const rescan = document.createElement("button");
      rescan.type = "button";
      rescan.className = "btn-ghost btn-sm";
      rescan.disabled = browserProfilesScanning || !!state.import_in_progress;
      rescan.innerHTML = `${iconSvg("refresh", "icon-xs" + (browserProfilesScanning ? " import-spin" : ""))}<span>${browserProfilesScanning ? "Recherche…" : "Actualiser"}</span>`;
      rescan.addEventListener("click", () => {
        browserProfilesScanning = true;
        renderModal();
        send({ cmd: "scan_browser_profiles" });
      });
      head.append(title, rescan);
      card.appendChild(head);

      const sub = document.createElement("div");
      sub.className = "item-meta";
      sub.style.marginBottom = "10px";
      sub.textContent = "Lecture seule depuis Chrome, Edge, Brave, Opera GX, Opera ou Firefox. Seuls les mots de passe (et sites exclus) sont importés et chiffrés via Windows DPAPI.";
      card.appendChild(sub);

      if (!activeModal.selectedProfileId && browserProfiles.length > 0) {
        const preferred = browserProfiles.find(p => p.has_passwords) || browserProfiles[0];
        if (preferred) activeModal.selectedProfileId = preferred.id;
      }

      const listWrap = document.createElement("div");
      listWrap.className = "pref-group";
      listWrap.style.maxHeight = "260px";
      listWrap.style.overflowY = "auto";
      listWrap.style.marginBottom = "10px";

      if (browserProfilesScanning && !browserProfilesLoaded) {
        listWrap.innerHTML = `<div class="empty-state" style="padding:20px;"><div>Recherche des profils Chrome, Firefox, Edge, Opera GX, Brave…</div></div>`;
      } else if (browserProfiles.length > 0) {
        browserProfiles.forEach((prof) => {
          const isSel = !activeModal.customOpen && activeModal.selectedProfileId === prof.id;
          const row = document.createElement("button");
          row.type = "button";
          row.className = "import-source-row" + (isSel ? " selected" : "");
          row.setAttribute("role", "radio");
          row.setAttribute("aria-checked", isSel ? "true" : "false");
          const statusTxt = !prof.has_passwords
            ? "Aucune base de mots de passe détectée"
            : prof.passwords_locked
              ? "Base de mots de passe verrouillée (fermez ce navigateur)"
              : "Mots de passe prêts à importer";
          row.innerHTML = `
            <span class="import-radio" aria-hidden="true"><span class="import-radio-dot"></span></span>
            <span class="import-logo-frame sm">${browserLogoSvg(prof.browser, 20)}</span>
            <div class="import-source-info">
              <div class="import-source-name-line">
                <span class="import-source-browser">${escapeHtml(prof.browser_label)}</span>
                <span class="import-source-profile">${escapeHtml(prof.profile_name)}</span>
                ${prof.passwords_locked ? `<span class="import-lock-pill">${iconSvg("lock", "icon-xs")}<span>Verrouillé</span></span>` : ""}
              </div>
              <div class="import-source-avail">${escapeHtml(statusTxt)}</div>
            </div>
            ${isSel ? `<span class="import-source-check">${iconSvg("check", "icon-xs")}</span>` : ""}
          `;
          row.addEventListener("click", () => {
            activeModal.customOpen = false;
            activeModal.selectedProfileId = prof.id;
            renderModal();
          });
          listWrap.appendChild(row);
        });
      } else {
        listWrap.innerHTML = `<div class="empty-state" style="padding:18px;"><div>Aucun profil détecté automatiquement.</div><div class="empty-state-sub">Utilisez un dossier personnalisé ci-dessous ou l'import CSV.</div></div>`;
      }
      card.appendChild(listWrap);

      const custToggle = document.createElement("button");
      custToggle.type = "button";
      custToggle.className = "btn-ghost btn-sm";
      custToggle.style.marginBottom = "8px";
      custToggle.innerHTML = `${iconSvg("folder", "icon-xs")}<span>${activeModal.customOpen ? "Masquer le dossier personnalisé" : "Choisir un dossier de profil personnalisé…"}</span>`;
      custToggle.addEventListener("click", () => {
        activeModal.customOpen = !activeModal.customOpen;
        renderModal();
      });
      card.appendChild(custToggle);

      if (activeModal.customOpen) {
        const cRow = document.createElement("div");
        cRow.className = "import-custom-row";
        cRow.style.marginBottom = "10px";
        const sel = document.createElement("select");
        sel.className = "import-custom-select";
        [
          ["chrome", "Google Chrome"],
          ["firefox", "Mozilla Firefox"],
          ["opera_gx", "Opera GX"],
          ["edge", "Microsoft Edge"],
          ["brave", "Brave"],
          ["opera", "Opera"],
        ].forEach(([val, lbl]) => {
          const opt = document.createElement("option");
          opt.value = val;
          opt.textContent = lbl;
          opt.selected = activeModal.customBrowser === val;
          sel.appendChild(opt);
        });
        sel.addEventListener("change", () => { activeModal.customBrowser = sel.value; });
        const inp = document.createElement("input");
        inp.type = "text";
        inp.className = "import-custom-input";
        inp.placeholder = "C:\\Users\\...\\User Data\\Default";
        inp.value = activeModal.customPath || "";
        inp.addEventListener("input", () => {
          activeModal.customPath = inp.value;
          runBtn.disabled = !!state.import_in_progress || !inp.value.trim();
        });
        cRow.append(sel, inp);
        card.appendChild(cRow);
      }

      if (state.last_import_report && state.last_import_report.passwords_requested && (state.last_import_report.warnings || []).length > 0) {
        const warnBox = document.createElement("div");
        warnBox.className = "import-report-warn";
        warnBox.style.marginBottom = "10px";
        warnBox.innerHTML = state.last_import_report.warnings.map(w => `• ${escapeHtml(w)}`).join("<br>");
        card.appendChild(warnBox);
      }

      const foot = document.createElement("div");
      foot.className = "modal-footer";

      const fullImpBtn = document.createElement("button");
      fullImpBtn.type = "button";
      fullImpBtn.className = "btn-ghost btn-sm";
      fullImpBtn.style.marginRight = "auto";
      fullImpBtn.textContent = "Import complet…";
      fullImpBtn.title = "Ouvrir l'import complet (favoris, historique, cookies, onglets, mots de passe)";
      fullImpBtn.addEventListener("click", () => {
        closeModal();
        send({ cmd: "open_settings", section: "import" });
      });

      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "btn-secondary";
      cancelBtn.textContent = "Fermer";
      cancelBtn.addEventListener("click", closeModal);

      const selProf = !activeModal.customOpen
        ? browserProfiles.find(p => p.id === activeModal.selectedProfileId)
        : null;
      const runBtn = document.createElement("button");
      runBtn.type = "button";
      runBtn.className = "btn-primary";
      runBtn.disabled = !!state.import_in_progress || (activeModal.customOpen ? !(activeModal.customPath || "").trim() : !selProf);
      runBtn.innerHTML = `${iconSvg("key", "icon-xs")}<span>${state.import_in_progress ? "Import en cours…" : "Importer les mots de passe"}</span>`;
      runBtn.addEventListener("click", () => {
        send({
          cmd: "import_from_browser",
          profile_id: activeModal.customOpen ? "" : (activeModal.selectedProfileId || ""),
          custom_browser: activeModal.customOpen ? activeModal.customBrowser : null,
          custom_path: activeModal.customOpen ? (activeModal.customPath || "").trim() : null,
          options: {
            bookmarks: false,
            history: false,
            cookies: false,
            passwords: true,
            open_tabs: false,
            tabs_in_new_workspace: false,
            downloads: false,
            search_engine: false,
          },
        });
        closeModal();
      });

      foot.append(fullImpBtn, cancelBtn, runBtn);
      card.appendChild(foot);
    }
  }

<!-- src/routes/contacts/+page.svelte -->
<script lang="ts">
    import { invalidateAll } from '$app/navigation';
    import { page } from '$app/state';
    import { to_full_name } from '$lib';
    import { Api, AppCode, type PopsCommitteeContactCreateModel, type PopsCommitteeContactModel, type PopsCommitteeContactUpdateModel, type PopsSetChairmanAndTeamLeaderModel } from '$lib/api/nivam';
    import type { PageProps } from './$types';

    let { data }: PageProps = $props();


    let api = new Api({customFetch: fetch}).api;

    let contacts = $derived(data.contacts);
    let editingId = $state<string | null>(null);
    let editDraft = $state<PopsCommitteeContactUpdateModel>();
    let creating = $state(false);
    let createDraft = $state<PopsCommitteeContactCreateModel>();
    

    function startEdit(contact: PopsCommitteeContactModel) {
        editingId = contact.id;
        editDraft = {
            first_name: contact.first_name,
            middle_name: contact.middle_name,
            last_name: contact.last_name,
            email: contact.email,
            phone: contact.phone
        };
    }
    const cancelEdit = () => { editingId = null };
    async function saveEdit(id: string) {
        errorMessage = null;
        const response = await api.updateCommitteeContact(id, editDraft);

        if (response.data.code === AppCode.NoSuchEntity) {
            errorMessage = 'kontakt už neexistuje';
        } else if (response.data.code !== AppCode.Success) {
            errorMessage = response.data.message ?? 'uloženie zlyhalo';
        } else {
                editingId = null;
            await invalidateAll();
        }
    }

    async function deleteContact(id: string) {
        errorMessage = null;

        const response = await api.deleteCommitteeContact(id);

        if (response.data.code === AppCode.Conflict) {
            errorMessage = response.data.message ?? 'kontakt je stále priradený';
        } else if (response.data.code === AppCode.NoSuchEntity) {
            errorMessage = 'kontakt už neexistuje';
            await invalidateAll();
        } else if (response.data.code !== AppCode.Success) {
            errorMessage = response.data.message ?? 'odstránenie zlyhalo';
        } else {
            await invalidateAll();
        }
    }
    function startCreate() {
        creating = true;
        createDraft = {
            first_name: '',
            middle_name: '',
            last_name: '',
            email: '',
            phone: ''
        };
    }
    const cancelCreate = () => { creating = false };
    async function submitCreate() {
        errorMessage = null;
        const response = await api.createCommitteeContact(page.params.school_year, createDraft);

        if (response.data.code !== AppCode.Created) {
            errorMessage = response.data.message ?? 'vytvorenie zlyhalo';
            return;
        }

        creating = false;
        await invalidateAll();
    }
    
    let selectedChairman = $state(data.pops_list?.map(p => p.chairman?.id ?? null) ?? []);
    let selectedTeamLeader = $state(data.pops_list?.map(p => p.team_leader_list.map(tl => tl.id)) ?? []);
    let selectedTeamLeaderCategory = $state(data.pops_list?.map(p => p.team_leader_list.map(tl => tl.category_list)) ?? []);

    
    function toggleCategory(category_list: string[][], j: number, category: string) {
        if(category_list[j].includes(category)) {
            category_list[j] = category_list[j].filter(c => c != category)
        } else {
            category_list[j].push(category);
        }
    }

    let errorMessage = $state<string | null>(null);


    async function postChairmenAndTeamLeaders() {
        
        const payload: PopsSetChairmanAndTeamLeaderModel[] = data.pops_list.map((pops, i) => ({
            pops_code: pops.code,
            chairman_contact_id: selectedChairman[i],
            team_leader_list: selectedTeamLeader[i].map((id, j) => ({
                contact_id: id,
                category_list: selectedTeamLeaderCategory[i][j]
            }))
        }));

        const response = await api.schoolYearPopsSetChairmanAndTeamLeader(page.params.school_year, payload);
        if (response.data.code !== AppCode.Success) {
            errorMessage = response.data.message ?? 'uloženie predsedov a vedúcich zlyhalo';
            return;
        }
        await invalidateAll();
    }

</script>

{#if errorMessage}
    <p style="color: red">{errorMessage}</p>
{/if}
<h1>Správa predsedov a vedúcich autorských kolektívov</h1>


<table class="table table-striped caption-top">
<caption> <h2>Zoznam aktuálnych kontaktov</h2> </caption>
    <thead class="table-dark">
        <tr>
            <th>meno</th>
            <th>stredné meno</th>
            <th>priezvisko</th>
            <th>email</th>
            <th>telefón</th>
            <th>akcia</th>
        </tr>
    </thead>
    <tbody>
        {#each contacts as contact}
        <tr>
            {#if editingId === contact.id}
                <td><input bind:value={editDraft.first_name} /></td>
                <td><input bind:value={editDraft.middle_name} /></td>
                <td><input bind:value={editDraft.last_name} /></td>
                <td><input bind:value={editDraft.email} /></td>
                <td><input bind:value={editDraft.phone} /></td>
                <td>
                    <button type="button" onclick={() => saveEdit(contact.id)} > uložiť </button>
                    <button type="button" onclick={cancelEdit}>zrušiť</button>
                </td>
            {:else}
                <td>{contact.first_name}</td>
                <td>{contact.middle_name}</td>
                <td>{contact.last_name}</td>
                <td>{contact.email}</td>
                <td>{contact.phone}</td>
                <td>
                    <button type="button" onclick={() => startEdit(contact)}>upraviť</button>
                    <button type="button" onclick={() => deleteContact(contact.id)} > odstrániť </button>
                </td>
            {/if}
        </tr>
        {/each}

        {#if creating}
        <tr>
            <td><input bind:value={createDraft.first_name} /></td>
            <td><input bind:value={createDraft.middle_name} /></td>
            <td><input bind:value={createDraft.last_name} /></td>
            <td><input bind:value={createDraft.email} /></td>
            <td><input bind:value={createDraft.phone} /></td>
            <td>
                <button type="button" onclick={submitCreate}>vytvor nový kontakt</button>
                <button type="button" onclick={cancelCreate}>zrušiť</button>
            </td>
        </tr>
        {/if}
    </tbody>
</table>

{#if !creating}
    <button type="button" onclick={startCreate}>pridať kontakt</button>
{/if}



<h2>Zoznam predsedov a vedúcich autorských kolektívov</h2>
<button onclick={postChairmenAndTeamLeaders}>Ulož zmeny predsedov a vedúcich</button>

{#each data.pops_list as pops, i}
<h3 id={pops.code}>{pops.name}</h3>
<div class="row">
    <div class="col-3">
        <b>Kód</b>: {pops.code} <br>
        <b>Ročník</b>: {pops.volume} <br>
        <b>Predseda</b>: 
            <select bind:value={selectedChairman[i]}>
                <option value={null}>— vyberte kontakt —</option>
                {#each data.contacts as contact}
                <option value={contact.id} selected={pops.chairman?.id == contact.id}> {to_full_name(contact)} </option>
                {/each}
            </select>
         <br>
    </div>
    <div class="col-9">
     <table class="table table-striped caption-top">
     <caption><b>Autorský kolektív</b></caption>
        <thead class="table-dark">
            <tr>
                <th>Vedúci</th>
                {#each pops.category_list as category}
                <th>{category}</th>
                {/each}
                <th>akcia</th>
            </tr>
        </thead>
        <tbody>
            {#each selectedTeamLeader[i] as leader, j}
            <tr>
                <td>
                    <select bind:value={selectedTeamLeader[i][j]}>
                        <option value="">— vyberte kontakt —</option>
                        {#each data.contacts as contact}
                        <option value={contact.id} selected={leader === contact.id}> {to_full_name(contact)} </option>
                        {/each}
                    </select>
                </td>
                {#each pops.category_list as category}
                <td> 
                    <input 
                    type="checkbox"
                    checked={selectedTeamLeaderCategory[i][j].includes(category)}
                    onchange={() => toggleCategory(selectedTeamLeaderCategory[i], j, category)}
                    /> 
                </td>
                {/each}
                <td> 
                    <button onclick={() => selectedTeamLeader[i] = selectedTeamLeader[i]?.filter(tl => tl != leader)}>odstrániť</button>
                </td>
            </tr>
            {/each}
        </tbody>
    </table>
    <button onclick={() => {
        selectedTeamLeader[i]?.push("");
        selectedTeamLeaderCategory[i].push([])}
        }>
        pridaj vedúceho
    </button>
    </div>
</div>
<hr>
{/each}
Read the following items:
- schema 'round_document_submission' in 'api/migrations/0002_round_document_submission.up.sql'
- reference html page 'tasks/document_submission.html'


Consider a regular expression for document_name: `{pos_abbrev}{pos_volume}{round_code}{category_code}{competition_document_part?}{competition_document_type}{school_year=27}{?translation_code}.{document_ext}'`

Your task is to do the following:
1. In api parse an env variable 'DOCUMENT_DIR' wich points to a dir where submitted files will be saved e.g. './data/pos-documents'
2. Create an api POST endpoint '/api/document/{pos_code}/{pos_round}/{pos_category}/submit/'
  - constume a list of { file: <encodedFileData>, metadata: { <remaining columns required by round_category_submission_info> }}
  - validate and return an error if no entry exist in 'pos_round_category' or db returns an unique constraint error
  - add rows to 'round_document_submission' from metadata
  - write the files to 'DOCUMENT_DIR/{pos_code}/{pos_round}/{pos_category}/<document_name>' where document_name is formatted from metadata
3. Create an api GET endpoint '/api/document/{pos_code}/{pos_round}/{pos_category}/' returning rows from 'round_document_submission'
4. Create a webpage '/documents/{pos_code}/{pos_round}/{pos_category}' based on 'tasks/document_submission.html
  - fetch relevant enums
  - GET '/api/document/{pos_code}/{pos_round}/{pos_category}/' and display the items in a table under lvl. 2 heading "Zoznam odovzdaných dokumentov"
  - add level 2. "Nahrávanie dokumentov" heading where an user can upload documents (select one or more)
  - display each file for upload in a table (in reference page the table under <h1>File submission</h1>)
    - new uploaded files are added to the bottom (in other words are not fully replacing the contents of an old table)
    - rows can be removed by a button (or cleaned completely by button 'Zrušiť všetky nahrané súbory')
  - parse each file name againts do document_name prefilling the columns and reporting errors or duplicates
  - button for submitting uploaded fiels and metadata with POST to '/api/document/{pos_code}/{pos_round}/{pos_category}/submit/'
  - on success, refresh the page

package org.jwvd.portability.qa;
import android.app.*;
import android.content.*;
import android.os.*;
import android.view.View;
import android.widget.*;
import android.graphics.Color;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.database.Cursor;
import android.text.TextWatcher;
import android.text.Editable;
import java.text.Normalizer;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import java.nio.charset.StandardCharsets;

public final class MainActivity extends Activity {
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Deque<CatalogClient.Entry> history=new ArrayDeque<>();
    private LinearLayout items;private TextView status,heading;private Spinner langs,qualities;private CheckBox subtitled;
    private Button back,load,languageLoad,stop,batch;private TextView selectedCount;private EditText filter;private CatalogClient.Category current;private final Map<String,CatalogClient.Entry> selected=new LinkedHashMap<>();private volatile boolean cancel=false;private boolean transferring=false;private Uri whisperModel;private volatile boolean whisperRunning=false;private Spinner rate;private List<CatalogClient.Entry> languages=new ArrayList<>();
    private static class Scanned {final Uri source;final LibraryTools.Match match;final String filename;Scanned(Uri s,LibraryTools.Match m){this(s,m,LibraryTools.organizedName(m,true));}Scanned(Uri s,LibraryTools.Match m,String n){source=s;match=m;filename=n;}}
    private boolean audioDescriptions=false,documentPdf=false,documentTimes=false,autoSubtitles=false;private int newsDays=30,newsKind=0;private List<SubtitleBatch.Item> subtitleQueue=Collections.emptyList();private int organizeMode=0;private String organizeTemplate="{Catégorie}/{Année}";private boolean originalNames=false;private List<Scanned> scanned=new ArrayList<>();private List<CatalogClient.Entry> indexCache;private String indexLang="";private boolean indexAudioDescriptions=true;private String lang="F";private boolean busy=false;private File pending;private boolean exporting=false;
    private long activeRate(){return new long[]{0,512*1024,1024*1024,2*1024*1024}[rate.getSelectedItemPosition()];}
    private int activeQuality(){return new int[]{240,360,480,720,1080,Integer.MAX_VALUE}[qualities.getSelectedItemPosition()];}
    interface Action {void run();}
    interface Job {void run() throws Exception;}
    private Button button(LinearLayout parent,String name,final Action action){
        Button b=new Button(this);b.setText(name);b.setAllCaps(false);
        b.setOnClickListener(new View.OnClickListener(){public void onClick(View v){action.run();}});parent.addView(b);return b;
    }
    private TextView text(LinearLayout parent,String value,int size){TextView v=new TextView(this);v.setText(value);v.setTextSize(size);parent.addView(v);return v;}
    private void runJob(String note,final Job job){
        if(busy||exporting)return;busy=true;status.setText(note);updateControls();
        worker.submit(new Runnable(){public void run(){try{job.run();}catch(final Exception e){runOnUiThread(new Runnable(){public void run(){status.setText("Erreur : "+e.getMessage());}});}finally{runOnUiThread(new Runnable(){public void run(){busy=false;updateControls();}});}}});
    }
    private void updateControls(){for(Button b:new Button[]{back,load,languageLoad,batch})if(b!=null)b.setEnabled(!busy&&!exporting);if(back!=null)back.setEnabled(!busy&&!exporting&&history.size()>1);if(batch!=null)batch.setEnabled(!busy&&!exporting&&!selected.isEmpty());if(stop!=null)stop.setEnabled(transferring);if(selectedCount!=null)selectedCount.setText(selected.size()+" vidéo(s) sélectionnée(s)");}
    @Override public void onCreate(Bundle state){
        super.onCreate(state);android.content.SharedPreferences pref=getPreferences(0);lang=pref.getString("language","F");audioDescriptions=pref.getBoolean("audioDescriptions",false);autoSubtitles=pref.getBoolean("autoSubtitles",false);organizeMode=Math.max(0,Math.min(4,pref.getInt("layout",0)));organizeTemplate=pref.getString("layoutTemplate","{Catégorie}/{Année}");originalNames=pref.getBoolean("originalNames",false);newsDays=pref.getInt("newsDays",30);newsKind=pref.getInt("newsKind",0);ScrollView scroll=new ScrollView(this);LinearLayout root=new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);int p=(int)(16*getResources().getDisplayMetrics().density);root.setPadding(p,p*3,p,p);
        text(root,"JW Video Downloader",26);text(root,"Version DEV indépendante • Catalogue et téléchargement vidéo",14);
        status=text(root,"Sélectionnez une langue pour commencer.",15);status.setPadding(0,p,0,p);
        langs=new Spinner(this);root.addView(langs);
        languages.add(new CatalogClient.Entry("F","Français",null));languages.add(new CatalogClient.Entry("E","English",null));languages.add(new CatalogClient.Entry("S","Español",null));languages.add(new CatalogClient.Entry("O","Nederlands",null));displayLangs();
        languageLoad=button(root,"Actualiser les langues",new Action(){public void run(){loadLanguages();}});
        qualities=new Spinner(this);qualities.setAdapter(adapter(Arrays.asList("240p","360p","480p","720p","1080p","Meilleure qualité")));qualities.setSelection(Math.max(0,Math.min(5,getPreferences(0).getInt("quality",3))));root.addView(qualities);
        rate=new Spinner(this);rate.setAdapter(adapter(Arrays.asList("Vitesse libre","512 Kio/s","1 Mio/s","2 Mio/s")));rate.setSelection(Math.max(0,Math.min(3,getPreferences(0).getInt("rate",0))));root.addView(rate);
        subtitled=new CheckBox(this);subtitled.setText("Préférer les sous-titres incrustés");subtitled.setChecked(getPreferences(0).getBoolean("subtitled",false));root.addView(subtitled);
        load=button(root,"Ouvrir le catalogue",new Action(){public void run(){if(!busy&&!exporting){String next=languages.get(langs.getSelectedItemPosition()).key;if(!next.equals(lang))selected.clear();lang=next;open(new CatalogClient.Entry("VideoOnDemand","Vidéos",null),0);}}});
        back=button(root,"‹ Catégorie précédente",new Action(){public void run(){if(history.size()>1&&!busy&&!exporting){Iterator<CatalogClient.Entry> i=history.iterator();i.next();open(i.next(),2);}}});
        selectedCount=text(root,"0 vidéo sélectionnée",14);
        button(root,"Cocher les vidéos affichées",new Action(){public void run(){selectDisplayed();}});
        button(root,"Voir la sélection",new Action(){public void run(){showSelection();}});
        button(root,"Tout décocher",new Action(){public void run(){if(!busy&&!exporting){selected.clear();render();updateControls();}}});
        batch=button(root,"Télécharger la sélection",new Action(){public void run(){chooseFolder();}});
        stop=button(root,"Arrêter le téléchargement",new Action(){public void run(){cancel=true;if(whisperRunning&&WhisperNative.available)WhisperNative.stop();status.setText("Arrêt demandé — reprise possible.");}});
        button(root,"Activités",new Action(){public void run(){showJournal();}});
        button(root,"Exporter le journal",new Action(){public void run(){exportJournal();}});
        button(root,"Convertir les sous-titres en Word ou PDF",new Action(){public void run(){chooseSubtitleDocument();}});
        button(root,"Quoi de neuf et guide hors ligne",new Action(){public void run(){showGuide();}});
        button(root,"Recherche dans tout le catalogue",new Action(){public void run(){searchPrompt();}});
        button(root,"Nouvelles vidéos et mises à jour",new Action(){public void run(){newsPrompt();}});
        button(root,"Ouvrir un lien JW.org",new Action(){public void run(){linkPrompt();}});
        button(root,"Exporter la liste CSV",new Action(){public void run(){exportList();}});
        button(root,"Analyser un dossier (lecture seule)",new Action(){public void run(){chooseScan();}});
        button(root,"Ranger et renommer les fichiers vérifiés",new Action(){public void run(){chooseOrganize();}});
        button(root,"Sous-titres manquants de la sélection",new Action(){public void run(){chooseBatchSubtitles(false);}});
        button(root,"Sous-titres des fichiers vérifiés",new Action(){public void run(){chooseBatchSubtitles(true);}});
        button(root,"Réglages et premier lancement",new Action(){public void run(){showSetup();}});
        button(root,"Dossier de téléchargement",new Action(){public void run(){chooseRoot();}});
        button(root,"Vidéos téléchargées et corbeille",new Action(){public void run(){manageVideos();}});
        button(root,"Générer des sous-titres (Whisper local)",new Action(){public void run(){chooseWhisper();}});
        button(root,"Aide et protection des fichiers",new Action(){public void run(){new AlertDialog.Builder(MainActivity.this).setTitle("Dossier indépendant").setMessage("Choisissez un dossier réservé à JW Video Downloader DEV. Ne sélectionnez jamais les dossiers internes de JW Library : le renommage ou le classement peut perturber son fonctionnement. Les téléchargements ne sont pas automatiquement intégrés à JW Library.").setPositiveButton("Compris",null).show();}});
        filter=new EditText(this);filter.setSingleLine(true);filter.setHint("Filtrer les vidéos de cette catégorie");root.addView(filter);
        filter.addTextChangedListener(new TextWatcher(){public void beforeTextChanged(CharSequence s,int start,int count,int after){}public void onTextChanged(CharSequence s,int start,int before,int count){render();}public void afterTextChanged(Editable e){}});
        heading=text(root,"Vidéos",20);items=new LinearLayout(this);items.setOrientation(LinearLayout.VERTICAL);root.addView(items);
        button(root,"Tester le moteur natif",new Action(){public void run(){try{String hash=new String(NativeCore.md5("abc".getBytes(StandardCharsets.UTF_8)),StandardCharsets.UTF_8);status.setText(hash.equals("900150983cd24fb0d6963f7d28e17f72")?"Moteur natif : OK":"Moteur natif : erreur");}catch(Throwable e){status.setText("Moteur natif indisponible");}}});
        scroll.addView(root);setContentView(scroll);updateControls();if(!pref.getString("rootUri","").isEmpty()&&RootAccess.load(getContentResolver(),pref)==null)status.setText("Dossier mémorisé introuvable : choisissez de nouveau le dossier.");if(!pref.getBoolean("setupCompleted",false))showSetup();
    }
    private void saveSettings(){
        getPreferences(0).edit().putString("language",lang).putInt("quality",qualities.getSelectedItemPosition()).putInt("rate",rate.getSelectedItemPosition()).putBoolean("subtitled",subtitled.isChecked()).putInt("layout",organizeMode).putString("layoutTemplate",organizeTemplate).putBoolean("originalNames",originalNames).putInt("newsDays",newsDays).putInt("newsKind",newsKind).putBoolean("audioDescriptions",audioDescriptions).putBoolean("autoSubtitles",autoSubtitles).apply();
    }
    private void showSetup(){
        if(busy||exporting)return;
        LinearLayout form=new LinearLayout(this);form.setOrientation(LinearLayout.VERTICAL);
        text(form,"Choisissez votre langue, qualité, vitesse et classement. Les dossiers JW Library sont protégés.",14);
        List<String> labels=new ArrayList<>();for(CatalogClient.Entry e:languages)labels.add(e.title+" ["+e.key+"]");
        final Spinner language=new Spinner(this);language.setAdapter(adapter(labels));language.setSelection(langs.getSelectedItemPosition());form.addView(language);
        final Spinner q=new Spinner(this);q.setAdapter(adapter(Arrays.asList("240p","360p","480p","720p","1080p","Meilleure qualité")));q.setSelection(qualities.getSelectedItemPosition());form.addView(q);
        final Spinner speed=new Spinner(this);speed.setAdapter(adapter(Arrays.asList("Vitesse libre","512 Kio/s","1 Mio/s","2 Mio/s")));speed.setSelection(rate.getSelectedItemPosition());form.addView(speed);
        final Spinner mode=new Spinner(this);mode.setAdapter(adapter(Arrays.asList("Catégorie, sous-catégorie","Dossiers imbriqués","Catégorie seule","Sans sous-dossier","Modèle personnalisé")));mode.setSelection(organizeMode);form.addView(mode);
        final EditText tpl=new EditText(this);tpl.setText(organizeTemplate);form.addView(tpl);
        final CheckBox orig=new CheckBox(this);orig.setText("Conserver les noms d’origine");orig.setChecked(originalNames);form.addView(orig);
        final CheckBox sub=new CheckBox(this);sub.setText("Préférer les sous-titres incrustés");sub.setChecked(subtitled.isChecked());form.addView(sub);
        final CheckBox separate=new CheckBox(this);separate.setText("Télécharger aussi les sous-titres séparés disponibles");separate.setChecked(autoSubtitles);form.addView(separate);
        final CheckBox ad=new CheckBox(this);ad.setText("Inclure la catégorie Audiodescription");ad.setChecked(audioDescriptions);form.addView(ad);
        ScrollView sc=new ScrollView(this);sc.addView(form);
        new AlertDialog.Builder(this).setTitle("Configuration de JW Video Downloader").setView(sc).setNegativeButton("Plus tard",null).setPositiveButton("Enregistrer",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            String next=languages.get(language.getSelectedItemPosition()).key;if(!next.equals(lang)){selected.clear();history.clear();current=null;items.removeAllViews();}
            lang=next;langs.setSelection(language.getSelectedItemPosition());qualities.setSelection(q.getSelectedItemPosition());rate.setSelection(speed.getSelectedItemPosition());organizeMode=mode.getSelectedItemPosition();organizeTemplate=tpl.getText().toString();originalNames=orig.isChecked();subtitled.setChecked(sub.isChecked());autoSubtitles=separate.isChecked();if(audioDescriptions!=ad.isChecked()){audioDescriptions=ad.isChecked();indexCache=null;history.clear();selected.clear();current=null;items.removeAllViews();}saveSettings();getPreferences(0).edit().putBoolean("setupCompleted",true).apply();updateControls();status.setText("Configuration enregistrée.");
        }}).show();
    }
    private void newsPrompt(){
        if(busy||exporting)return;LinearLayout form=new LinearLayout(this);form.setOrientation(LinearLayout.VERTICAL);
        final Spinner days=new Spinner(this);days.setAdapter(adapter(Arrays.asList("7 jours","30 jours","90 jours","365 jours")));int[] values={7,30,90,365};int pos=1;for(int i=0;i<values.length;i++)if(values[i]==newsDays)pos=i;days.setSelection(pos);form.addView(days);
        final Spinner kind=new Spinner(this);kind.setAdapter(adapter(Arrays.asList("Nouveautés et mises à jour","Nouvelles vidéos","Mises à jour")));kind.setSelection(Math.max(0,Math.min(2,newsKind)));form.addView(kind);
        new AlertDialog.Builder(this).setTitle("Période des nouveautés").setView(form).setNegativeButton("Annuler",null).setPositiveButton("Afficher",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){newsDays=new int[]{7,30,90,365}[days.getSelectedItemPosition()];newsKind=kind.getSelectedItemPosition();saveSettings();catalogAction("",true);}}).show();
    }
    private ArrayAdapter<String> adapter(List<String> labels){ArrayAdapter<String> a=new ArrayAdapter<>(this,android.R.layout.simple_spinner_item,labels);a.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);return a;}
    private void displayLangs(){List<String> labels=new ArrayList<>();int pos=0;for(int n=0;n<languages.size();n++){CatalogClient.Entry e=languages.get(n);labels.add(e.title+" ["+e.key+"]");if(e.key.equals(lang))pos=n;}langs.setAdapter(adapter(labels));if(!labels.isEmpty())langs.setSelection(pos);}
    private void loadLanguages(){runJob("Chargement des langues…",new Job(){public void run() throws Exception{final List<CatalogClient.Entry> list=CatalogClient.languages();if(list.isEmpty())throw new IOException("Aucune langue");runOnUiThread(new Runnable(){public void run(){languages=list;displayLangs();status.setText(list.size()+" langues disponibles");}});}});}
    private void open(final CatalogClient.Entry e,final int mode){
        runJob("Chargement de "+e.title+"…",new Job(){public void run() throws Exception{final CatalogClient.Category c=CatalogClient.category(lang,e.key,audioDescriptions);
            runOnUiThread(new Runnable(){public void run(){
                if(mode==0)history.clear();else if(mode==2){history.pop();history.pop();}
                history.push(e);current=c;filter.setText("");render();
                status.setText(c.children.size()+" catégories · "+c.media.size()+" vidéos");updateControls();
            }});
        }});
    }
    private void select(final CatalogClient.Entry media){
        if(busy||exporting)return;
        final MediaPolicy.VideoFile f=MediaPolicy.pick(media.files,activeQuality(),subtitled.isChecked());
        if(f==null){status.setText("Aucun fichier MP4 disponible.");return;}
        String note=f.label+" · "+String.format(Locale.FRANCE,"%.1f Mo",f.size/1000000.0)+(media.published.isEmpty()?"":"\nPublication : "+media.published.substring(0,Math.min(10,media.published.length())))+(media.updated.isEmpty()?"":"\nMise à jour : "+media.updated.substring(0,Math.min(10,media.updated.length())));
        AlertDialog.Builder d=new AlertDialog.Builder(this).setTitle(media.title).setMessage(note).setNegativeButton("Annuler",null);
        d.setPositiveButton("Télécharger MP4",new DialogInterface.OnClickListener(){public void onClick(DialogInterface dialog,int which){prepareVideo(media.title,f);}});
        if(MediaPolicy.trusted(f.subtitle))d.setNeutralButton("Sous-titres SRT",new DialogInterface.OnClickListener(){public void onClick(DialogInterface dialog,int which){prepareSubtitle(media.title,f);}});
        d.show();
    }
    private void searchPrompt(){
        if(busy||exporting)return;final EditText input=new EditText(this);input.setSingleLine(true);input.setHint("Titre ou mots-clés");
        new AlertDialog.Builder(this).setTitle("Recherche dans tout le catalogue").setView(input).setNegativeButton("Annuler",null).setPositiveButton("Chercher",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){String q=input.getText().toString().trim();if(!q.isEmpty())catalogAction(q,false);}}).show();
    }
    private void catalogAction(final String query,final boolean news){
        if(busy||exporting)return;final String chosen=languages.get(langs.getSelectedItemPosition()).key;
        if(!lang.equals(chosen)){selected.clear();lang=chosen;}cancel=false;transferring=true;
        runJob("Lecture du catalogue complet…",new Job(){public void run() throws Exception{
            try{
                if(indexCache==null||!indexLang.equals(chosen)||indexAudioDescriptions!=audioDescriptions||news){
                    indexCache=CatalogClient.index(chosen,"VideoOnDemand",new CatalogClient.Progress(){public void update(final long count){runOnUiThread(new Runnable(){public void run(){status.setText("Catalogue : "+count+" catégories lues…");}});}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}},audioDescriptions);
                    indexLang=chosen;indexAudioDescriptions=audioDescriptions;
                }
                List<CatalogClient.Entry> result=new ArrayList<>();
                if(news){
                    Set<String> old=getPreferences(0).getStringSet("known-"+chosen,null), known=new HashSet<>();
                    String day=new java.text.SimpleDateFormat("yyyy-MM-dd",Locale.ROOT).format(new Date(System.currentTimeMillis()-newsDays*86400000L));
                    for(CatalogClient.Entry e:indexCache){known.add(e.key);if(SubtitleBatch.inPeriod(e.published,e.updated,day,newsKind))result.add(e);}
                    getPreferences(0).edit().putStringSet("known-"+chosen,known).apply();
                    Collections.sort(result,new Comparator<CatalogClient.Entry>(){public int compare(CatalogClient.Entry a,CatalogClient.Entry b){return b.published.compareTo(a.published);}});
                }else{for(CatalogClient.Entry e:indexCache)if(LibraryTools.matches(e.title,query))result.add(e);}
                final CatalogClient.Category c=new CatalogClient.Category(news?"Nouveautés et mises à jour":"Recherche : "+query,Collections.<CatalogClient.Entry>emptyList(),result);
                runOnUiThread(new Runnable(){public void run(){history.clear();current=c;filter.setText("");render();status.setText(c.media.size()+" résultat(s) sur "+indexCache.size()+" vidéos");}});
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private void linkPrompt(){
        if(busy||exporting)return;final EditText input=new EditText(this);input.setSingleLine(true);input.setHint("https://www.jw.org/finder?…");
        new AlertDialog.Builder(this).setTitle("Lien vidéo ou catégorie JW.org").setView(input).setNegativeButton("Annuler",null).setPositiveButton("Ouvrir",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            try{
                final LibraryTools.Link link=LibraryTools.parse(input.getText().toString(),lang);
                if(!lang.equals(link.lang)){lang=link.lang;selected.clear();}
                if(link.category){open(new CatalogClient.Entry(link.key,link.key,null),0);return;}
                runJob("Recherche du lien…",new Job(){public void run() throws Exception{
                    final List<CatalogClient.Entry> result=CatalogClient.mediaItem(link.lang,link.key);
                    runOnUiThread(new Runnable(){public void run(){history.clear();current=new CatalogClient.Category("Lien JW.org",Collections.<CatalogClient.Entry>emptyList(),result);filter.setText("");render();status.setText(result.size()+" vidéo(s)");}});
                }});
            }catch(Exception e){status.setText(e.getMessage());}
        }}).show();
    }
    private void exportList(){
        if(busy||exporting)return;
        final List<CatalogClient.Entry> list=selected.isEmpty()?(current==null?Collections.<CatalogClient.Entry>emptyList():new ArrayList<>(current.media)):new ArrayList<>(selected.values());
        if(list.isEmpty()){status.setText("Aucune vidéo à exporter.");return;}
        final String language=lang;final int quality=activeQuality();final boolean prefer=subtitled.isChecked();
        runJob("Préparation CSV…",new Job(){public void run() throws Exception{
            File f=File.createTempFile("jwvd-",".csv",getCacheDir());
            try(OutputStream out=new FileOutputStream(f)){out.write(LibraryTools.export(language,list,quality,prefer).getBytes(StandardCharsets.UTF_8));}
            ready(f,"JW-Video-Downloader-"+language+".csv","text/csv",list.size()+" vidéo(s) exportées.");
        }});
    }
    private void chooseScan(){
        if(busy||exporting)return;
        new AlertDialog.Builder(this).setTitle("Analyse en lecture seule").setMessage("Recherche les noms de fichiers originaux du catalogue et vérifie leur taille et MD5 lorsque disponibles. Aucun fichier ne sera déplacé, renommé ni supprimé. Ne choisissez pas les dossiers JW Library.").setNegativeButton("Annuler",null).setPositiveButton("Choisir",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),93);}catch(ActivityNotFoundException e){exporting=false;updateControls();status.setText("Sélecteur indisponible.");}
        }}).show();
    }
    private void scanFolder(final Uri tree){
        if(busy||exporting)return;
        if(LibraryTools.protectedFolder(tree.toString())){status.setText("Dossier JW Library refusé.");return;}
        final String chosen=lang;scanned.clear();cancel=false;transferring=true;
        runJob("Analyse en lecture seule…",new Job(){public void run() throws Exception{
            try{
                if(indexCache==null||!indexLang.equals(chosen)||!indexAudioDescriptions){indexCache=CatalogClient.index(chosen,"VideoOnDemand",new CatalogClient.Progress(){public void update(final long count){runOnUiThread(new Runnable(){public void run(){status.setText("Catalogue : "+count+" catégories…");}});}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});indexLang=chosen;indexAudioDescriptions=true;}
                Map<String,List<LibraryTools.Match>> files=LibraryTools.fileIndex(indexCache);
                ArrayDeque<String> dirs=new ArrayDeque<>();Set<String> seen=new HashSet<>();dirs.add(DocumentsContract.getTreeDocumentId(tree));
                int total=0,matched=0,verified=0;final List<Scanned> verifiedFiles=new ArrayList<>();StringBuilder report=new StringBuilder("\uFEFFNom;Titre reconnu;Vérification\r\n");
                while(!dirs.isEmpty()&&!cancel){
                    String id=dirs.removeFirst();if(!seen.add(id)||LibraryTools.protectedFolder(id)||id.endsWith("/_Corbeille JWVD")||id.contains("/_Corbeille JWVD/"))continue;
                    if(seen.size()>1000||total>10000)throw new IOException("Limite de sécurité de l’analyse atteinte");
                    Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
                    String[] cols={DocumentsContract.Document.COLUMN_DOCUMENT_ID,DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_MIME_TYPE,DocumentsContract.Document.COLUMN_SIZE};
                    try(Cursor cursor=getContentResolver().query(children,cols,null,null,null)){
                        if(cursor==null)throw new IOException("Dossier inaccessible");
                        while(cursor.moveToNext()&&!cancel){
                            String child=cursor.getString(0),name=cursor.getString(1),mime=cursor.getString(2);long size=cursor.isNull(3)?-1:cursor.getLong(3);
                            if(DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)){dirs.add(child);continue;}
                            if(name==null||!name.toLowerCase(Locale.ROOT).endsWith(".mp4"))continue;
                            if(++total>10000)throw new IOException("Limite de 10 000 vidéos atteinte");
                            LibraryTools.Match m=LibraryTools.identify(files,name,size);String state="Non reconnu",title="";
                            if(m!=null){matched++;title=m.entry.title;state="Nom et taille compatibles";
                                if(!m.file.md5.isEmpty()){
                                    java.security.MessageDigest md=java.security.MessageDigest.getInstance("MD5");
                                    Uri doc=DocumentsContract.buildDocumentUriUsingTree(tree,child);
                                    try(InputStream in=getContentResolver().openInputStream(doc)){
                                        if(in==null)throw new IOException("Lecture indisponible");byte[] b=new byte[65536];int n;while((n=in.read(b))!=-1){if(cancel)throw new InterruptedIOException("Analyse interrompue");md.update(b,0,n);}
                                        if(CatalogClient.hex(md.digest()).equalsIgnoreCase(m.file.md5)){verified++;state="MD5 conforme";verifiedFiles.add(new Scanned(doc,m,name));}else state="MD5 différent";
                                    }catch(IOException e){state="Vérification non terminée";}
                                }
                            }
                            report.append(LibraryTools.csv(name)).append(';').append(LibraryTools.csv(title)).append(';').append(LibraryTools.csv(state)).append("\r\n");
                        }
                    }
                }
                if(cancel)throw new InterruptedIOException("Analyse interrompue, aucun fichier modifié");
                runOnUiThread(new Runnable(){public void run(){scanned=verifiedFiles;}});
                File output=File.createTempFile("jwvd-scan-",".csv",getCacheDir());
                try(OutputStream out=new FileOutputStream(output)){out.write(report.toString().getBytes(StandardCharsets.UTF_8));}
                ready(output,"JW-Video-Downloader-analyse.csv","text/csv",total+" MP4, "+matched+" reconnus, "+verified+" MD5 conformes.");
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private void chooseOrganize(){
        if(busy||exporting)return;
        if(scanned.isEmpty()){status.setText("Analysez d’abord un dossier : seuls les fichiers MD5 conformes seront copiés.");return;}
        LinearLayout options=new LinearLayout(this);options.setOrientation(LinearLayout.VERTICAL);
        text(options,scanned.size()+" fichier(s) vérifié(s). Les originaux restent intacts.",14);
        final Spinner modes=new Spinner(this);modes.setAdapter(adapter(Arrays.asList("Catégorie, sous-catégorie","Dossiers imbriqués","Catégorie seule","Sans sous-dossier","Modèle personnalisé")));modes.setSelection(organizeMode);options.addView(modes);
        final EditText tpl=new EditText(this);tpl.setText(organizeTemplate);tpl.setHint("{Catégorie}/{Année}");options.addView(tpl);
        final CheckBox orig=new CheckBox(this);orig.setText("Conserver le nom d’origine");orig.setChecked(originalNames);options.addView(orig);
        new AlertDialog.Builder(this).setTitle("Ranger sans modifier les originaux").setView(options).setNegativeButton("Annuler",null).setPositiveButton("Choisir la destination",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            organizeMode=modes.getSelectedItemPosition();organizeTemplate=tpl.getText().toString();originalNames=orig.isChecked();saveSettings();
            exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE),94);}catch(ActivityNotFoundException e){exporting=false;updateControls();status.setText("Sélecteur indisponible.");}
        }}).show();
    }
    private void organize(final Uri tree){
        if(busy||exporting||scanned.isEmpty())return;
        if(LibraryTools.protectedFolder(tree.toString())){status.setText("Dossier JW Library refusé.");return;}
        final List<Scanned> list=new ArrayList<>(scanned);final String chosen=lang;final int mode=organizeMode;final String template=organizeTemplate;final boolean orig=originalNames;cancel=false;transferring=true;
        runJob("Classement de copies vérifiées…",new Job(){public void run() throws Exception{
            int ok=0,failed=0,skipped=0;Set<String> names=new HashSet<>();Map<String,Uri> categories=new HashMap<>();
            try{
                String id=DocumentsContract.getTreeDocumentId(tree);if(LibraryTools.protectedFolder(id))throw new IOException("Dossier JW Library refusé");
                Uri base=DocumentsContract.buildDocumentUriUsingTree(tree,id);
                Uri root=DestinationStore.folder(getContentResolver(),base,"JW Video Downloader DEV");
                if(root==null)throw new IOException("Dossier DEV non créé");
                Uri language=DestinationStore.folder(getContentResolver(),root,MediaPolicy.safeName(chosen));
                if(language==null)throw new IOException("Dossier de langue non créé");
                for(Scanned item:list){
                    if(cancel)break;List<String> path=LibraryTools.organizedFolders(item.match.entry,mode,template,chosen);String name=LibraryTools.organizedName(item.match,orig);String key=LibraryTools.androidFreeJoin(path,"/")+"/"+name;
                    if(!names.add(key))continue;
                    Uri dest=null;
                    try{
                        Uri folder=language;String prefix="";for(String part:path){prefix+="/"+part;Uri next=categories.get(prefix);if(next==null){next=DestinationStore.folder(getContentResolver(),folder,part);if(next==null)throw new IOException("Impossible de créer la catégorie");categories.put(prefix,next);}folder=next;}
                        if(DestinationStore.existingMatches(getContentResolver(),DestinationStore.find(getContentResolver(),folder,name),item.match.file.md5,new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}})){skipped++;continue;}
                        dest=DocumentsContract.createDocument(getContentResolver(),folder,"video/mp4",name);if(dest==null)throw new IOException("Impossible de créer la copie");
                        VerifiedCopy.copy(getContentResolver(),item.source,dest,item.match.file.size,item.match.file.md5,new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});
                        ok++;final String title=item.match.entry.title;runOnUiThread(new Runnable(){public void run(){record(title+" : copie classée et vérifiée");}});
                    }catch(Exception e){if(dest!=null)try{DocumentsContract.deleteDocument(getContentResolver(),dest);}catch(Exception ignored){} if(cancel)break;failed++;}
                }
                final String message=ok+" copie(s) classée(s), "+failed+" échec(s), "+skipped+" déjà conforme(s). Originaux inchangés."+(cancel?" Arrêt demandé.":"");
                runOnUiThread(new Runnable(){public void run(){status.setText(message);}});
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private void chooseBatchSubtitles(boolean verified){
        if(busy||exporting)return;List<SubtitleBatch.Item> queue=new ArrayList<>();
        if(verified){for(Scanned s:scanned){String name=SubtitleBatch.nameFor(s.filename);if(MediaPolicy.trusted(s.match.file.subtitle))queue.add(new SubtitleBatch.Item(name,s.match.file.subtitle));}}
        else{for(CatalogClient.Entry e:selected.values()){MediaPolicy.VideoFile f=MediaPolicy.pick(e.files,activeQuality(),subtitled.isChecked());if(f!=null&&MediaPolicy.trusted(f.subtitle))queue.add(new SubtitleBatch.Item(SubtitleBatch.nameFor(MediaPolicy.safeName(e.title)+"-"+f.label+".mp4"),f.subtitle));}}
        if(queue.isEmpty()){status.setText("Aucun sous-titre disponible pour "+(verified?"les fichiers vérifiés.":"la sélection."));return;}
        subtitleQueue=queue;
        new AlertDialog.Builder(this).setTitle("Sous-titres manquants").setMessage(queue.size()+" fichier(s) SRT disponibles. Choisissez le dossier indépendant contenant les vidéos : les SRT ou VTT déjà présents seront ignorés, les fichiers vidéo restent inchangés.").setNegativeButton("Annuler",null).setPositiveButton("Choisir",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE),97);}catch(ActivityNotFoundException e){exporting=false;updateControls();}}}).show();
    }
    private void downloadMissingSubtitles(final Uri tree){
        if(busy||exporting||subtitleQueue.isEmpty())return;
        final List<SubtitleBatch.Item> queue=new ArrayList<>(subtitleQueue);subtitleQueue=Collections.emptyList();cancel=false;transferring=true;
        runJob("Recherche des sous-titres manquants…",new Job(){public void run() throws Exception{
            try{
                final SubtitleStore.Result result=SubtitleStore.download(getContentResolver(),tree,queue,new SubtitleStore.Fetcher(){public byte[] fetch(String url)throws Exception{return CatalogClient.read(url,16*1024*1024);}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});
                final String message=result.saved+" SRT créé(s), "+result.skipped+" déjà présent(s) ou doublon(s), "+result.failed+" échec(s)."+(cancel?" Interrompu.":"");
                runOnUiThread(new Runnable(){public void run(){status.setText(message);record(message);}});
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private void chooseWhisper(){
        if(busy||exporting)return;
        if(!WhisperNative.available){status.setText("Moteur Whisper non inclus dans cette compilation.");return;}
        new AlertDialog.Builder(this).setTitle("Whisper hors ligne").setMessage("Choisissez un modèle Whisper.cpp .bin (base conseillé), puis un fichier vidéo ou audio local. Aucun fichier ne sera envoyé vers un serveur. Limite DEV : 30 minutes.").setNegativeButton("Annuler",null).setPositiveButton("Choisir le modèle",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE),95);}catch(ActivityNotFoundException e){exporting=false;updateControls();status.setText("Sélecteur indisponible.");}
        }}).show();
    }
    private void whisper(final Uri model,final Uri audio){
        if(busy||exporting||!WhisperNative.available)return;
        final String chosen=lang;cancel=false;whisperRunning=true;transferring=true;WhisperNative.reset();
        runJob("Préparation du modèle Whisper…",new Job(){public void run() throws Exception{
            File m=null,pcm=null,srt=null;boolean success=false;
            try{
                if(getCacheDir().getUsableSpace()<300L*1024*1024)throw new IOException("Espace disque insuffisant");
                m=File.createTempFile("jwvd-model-",".bin",getCacheDir());pcm=File.createTempFile("jwvd-audio-",".pcm",getCacheDir());srt=File.createTempFile("jwvd-whisper-",".srt",getCacheDir());
                long total=0;
                try(InputStream in=getContentResolver().openInputStream(model);OutputStream out=new FileOutputStream(m)){
                    if(in==null)throw new IOException("Modèle inaccessible");byte[] b=new byte[65536];int n;while((n=in.read(b))!=-1){if(cancel)throw new InterruptedIOException("Arrêt");total+=n;if(total>1200L*1024*1024)throw new IOException("Modèle trop grand; choisir base ou small");out.write(b,0,n);}
                }
                if(total<1024*1024)throw new IOException("Modèle invalide");
                runOnUiThread(new Runnable(){public void run(){status.setText("Décodage audio 16 kHz mono…");}});
                WhisperAudio.decode(MainActivity.this,audio,pcm,new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});
                if(cancel)throw new InterruptedIOException("Arrêt");
                runOnUiThread(new Runnable(){public void run(){status.setText("Whisper calcule les sous-titres localement…");}});
                int rc=WhisperNative.transcribe(m.getAbsolutePath(),pcm.getAbsolutePath(),srt.getAbsolutePath(),chosen,Math.max(1,Math.min(4,Runtime.getRuntime().availableProcessors()/2)));
                if(rc!=0)throw new IOException("Whisper : erreur "+rc+(rc==-4?" (interrompu)":""));
                if(srt.length()==0)throw new IOException("Aucune parole détectée");
                ready(srt,"sous-titres-whisper.srt","application/x-subrip","Sous-titres calculés hors ligne.");success=true;
            }finally{if(m!=null)m.delete();if(pcm!=null)pcm.delete();if(!success&&srt!=null)srt.delete();runOnUiThread(new Runnable(){public void run(){whisperRunning=false;transferring=false;updateControls();}});}
        }});
    }
    private void shareLink(CatalogClient.Entry media){
        String link=LibraryTools.finder(lang,media.natural);if(link.isEmpty()){status.setText("Lien indisponible.");return;}
        Intent i=new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT,link);
        startActivity(Intent.createChooser(i,"Partager le lien JW.org"));
    }
    private static String normalized(String s){return Normalizer.normalize(s,Normalizer.Form.NFD).replaceAll("\\p{M}","").toLowerCase(Locale.ROOT);}
    private String key(CatalogClient.Entry m){return lang+":"+(m.key.isEmpty()?m.title:m.key);}
    private void render(){
        if(items==null||current==null)return;items.removeAllViews();heading.setText(current.name);
        String q=normalized(filter.getText().toString().trim());
        for(final CatalogClient.Entry sub:current.children)if(q.isEmpty()||normalized(sub.title).contains(q))button(items,"› "+sub.title,new Action(){public void run(){open(sub,1);}});
        for(final CatalogClient.Entry m:current.media)if(q.isEmpty()||LibraryTools.matches(m.title,q)){
            LinearLayout row=new LinearLayout(this);row.setOrientation(LinearLayout.HORIZONTAL);items.addView(row);
            CheckBox check=new CheckBox(this);check.setContentDescription("Sélectionner "+m.title);check.setChecked(selected.containsKey(key(m)));row.addView(check);
            check.setOnCheckedChangeListener(new CompoundButton.OnCheckedChangeListener(){public void onCheckedChanged(CompoundButton v,boolean value){if(busy||exporting)return;if(value)selected.put(key(m),m);else selected.remove(key(m));updateControls();}});
            Button action=button(row,m.title,new Action(){public void run(){select(m);}});action.setLayoutParams(new LinearLayout.LayoutParams(0,-2,1));
            if(!m.natural.isEmpty()){Button share=button(row,"Lien",new Action(){public void run(){shareLink(m);}});share.setContentDescription("Partager le lien de "+m.title);}
        }
    }
    private void record(String item){
        String old=getPreferences(0).getString("journal","");
        String line=new java.text.SimpleDateFormat("yyyy-MM-dd HH:mm",Locale.ROOT).format(new Date())+" — "+item.replace('\n',' ')+"\n";
        String all=line+old;if(all.length()>24000)all=all.substring(0,24000);
        getPreferences(0).edit().putString("journal",all).apply();
    }
    private void showGuide(){new AlertDialog.Builder(this).setTitle("JW Video Downloader 4.19 DEV").setMessage("Notes de version Preview 13 : ouverture et partage des vidéos vérifiées, reprise du classement sans doublon, contrôle de la copie et corbeille réversible.\n\nGuide hors ligne : choisissez la langue et la qualité, ouvrez le catalogue, sélectionnez les vidéos, vérifiez la taille, puis choisissez un dossier indépendant. Analysez les fichiers en lecture seule avant de classer. Les vidéos existantes ne sont ni remplacées ni supprimées. Les sous-titres séparés et Whisper sont accessibles depuis le menu principal. Version DEV : aucune mise à jour automatique.").setPositiveButton("Fermer",null).show();}
    private void selectDisplayed(){if(busy||exporting||current==null)return;String q=filter.getText().toString().trim();for(CatalogClient.Entry e:current.media)if(q.isEmpty()||LibraryTools.matches(e.title,q))selected.put(key(e),e);render();updateControls();}
    private void showSelection(){StringBuilder b=new StringBuilder();for(CatalogClient.Entry e:selected.values())b.append(e.title).append("\n");new AlertDialog.Builder(this).setTitle(selected.size()+" vidéo(s) sélectionnée(s)").setMessage(b.length()==0?"Aucune vidéo sélectionnée.":b.toString()).setPositiveButton("Fermer",null).show();}
    private void exportJournal(){if(busy||exporting)return;final String journal=getPreferences(0).getString("journal","");if(journal.isEmpty()){status.setText("Aucune activité enregistrée.");return;}runJob("Export du journal…",new Job(){public void run()throws Exception{File f=File.createTempFile("jwvd-",".txt",getCacheDir());try(OutputStream out=new FileOutputStream(f)){out.write(journal.getBytes(StandardCharsets.UTF_8));}ready(f,"JW-Video-Downloader-journal.txt","text/plain","Journal prêt.");}});}
    private void chooseSubtitleDocument(){if(busy||exporting)return;final LinearLayout form=new LinearLayout(this);form.setOrientation(LinearLayout.VERTICAL);final Spinner format=new Spinner(this);format.setAdapter(adapter(Arrays.asList("Word (.docx)","PDF (.pdf)")));form.addView(format);final CheckBox times=new CheckBox(this);times.setText("Conserver les minutages");form.addView(times);new AlertDialog.Builder(this).setTitle("Convertir un fichier SRT ou VTT").setView(form).setNegativeButton("Annuler",null).setPositiveButton("Choisir le fichier",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){documentPdf=format.getSelectedItemPosition()==1;documentTimes=times.isChecked();exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE),98);}catch(ActivityNotFoundException e){exporting=false;updateControls();}}}).show();}
    private void convertDocument(final Uri uri){final boolean pdf=documentPdf,times=documentTimes;runJob("Conversion hors ligne…",new Job(){public void run()throws Exception{String title="Transcription";try(Cursor c=getContentResolver().query(uri,new String[]{android.provider.OpenableColumns.DISPLAY_NAME},null,null,null)){if(c!=null&&c.moveToFirst()&&c.getString(0)!=null)title=c.getString(0).replaceFirst("(?i)\\.(srt|vtt)$","");}byte[] data;try(InputStream in=getContentResolver().openInputStream(uri);ByteArrayOutputStream out=new ByteArrayOutputStream()){if(in==null)throw new IOException("Fichier indisponible");byte[] b=new byte[32768];int n;while((n=in.read(b))!=-1){if(out.size()+n>SubtitleDocuments.LIMIT)throw new IOException("Fichier trop volumineux");out.write(b,0,n);}data=out.toByteArray();}List<String> rows=SubtitleDocuments.paragraphs(data,times);String ext=pdf?".pdf":".docx";File f=File.createTempFile("jwvd-",ext,getCacheDir());boolean ok=false;try{if(pdf)SubtitleDocuments.pdf(f,title,rows);else SubtitleDocuments.docx(f,title,rows);ready(f,MediaPolicy.safeName(title)+ext,pdf?"application/pdf":"application/vnd.openxmlformats-officedocument.wordprocessingml.document","Document prêt.");ok=true;}finally{if(!ok)f.delete();}}});}
    private void showJournal(){new AlertDialog.Builder(this).setTitle("Activités").setMessage(getPreferences(0).getString("journal","Aucune activité enregistrée.")).setPositiveButton("Fermer",null).show();}
    private void prepareVideo(final String title,final MediaPolicy.VideoFile f){
        if(busy||exporting)return;
        final long speed=activeRate();cancel=false;transferring=true;
        runJob("Téléchargement en cours…",new Job(){public void run() throws Exception{
            File file=new File(getCacheDir(),CatalogClient.partialName(f));
            try{CatalogClient.download(f,file,new CatalogClient.Progress(){public void update(final long bytes){runOnUiThread(new Runnable(){public void run(){status.setText(String.format(Locale.FRANCE,"Téléchargement : %.1f / %.1f Mo",bytes/1000000.0,f.size/1000000.0));}});}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}},speed);
                ready(file,MediaPolicy.safeName(title)+"-"+f.label+".mp4","video/mp4",f.md5.isEmpty()?"Téléchargement terminé (MD5 absent).":"Intégrité MD5 vérifiée.");
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private void manageVideos(){
        if(busy||exporting)return;
        org.json.JSONArray all=ManagedFiles.read(getPreferences(0));final List<org.json.JSONObject> rows=new ArrayList<>();List<String> labels=new ArrayList<>();
        for(int i=0;i<all.length();i++){org.json.JSONObject o=all.optJSONObject(i);if(o==null)continue;rows.add(o);labels.add((o.has("pendingParent")?"À contrôler · ":o.optBoolean("trashed")?"Corbeille · ":"Disponible · ")+o.optString("name"));}
        if(rows.isEmpty()){new AlertDialog.Builder(this).setTitle("Corbeille").setMessage("Aucune vidéo créée et vérifiée par cette version. Les originaux et fichiers préexistants ne sont pas gérés par cette corbeille.").setPositiveButton("Fermer",null).show();return;}
        new AlertDialog.Builder(this).setTitle("Vidéos créées par JW Video Downloader").setItems(labels.toArray(new String[0]),new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){
            final org.json.JSONObject o=rows.get(w);
            if(o.optBoolean("trashed")||o.has("pendingParent")){confirmManagedMove(o);return;}
            new AlertDialog.Builder(MainActivity.this).setTitle(o.optString("name")).setItems(new String[]{"Ouvrir la vidéo","Partager la vidéo","Déplacer vers la corbeille"},new DialogInterface.OnClickListener(){public void onClick(DialogInterface dialog,int which){
                if(which==2)confirmManagedMove(o);else openManagedVideo(o.optString("id"),which==1);
            }}).setNegativeButton("Annuler",null).show();
        }}).setNegativeButton("Fermer",null).show();
    }
    private void openManagedVideo(final String id,final boolean share){
        runJob("Vérification de la vidéo…",new Job(){public void run()throws Exception{
            final Uri file=ManagedFiles.verifiedUri(getContentResolver(),getPreferences(0),id);
            final Intent action=ManagedFiles.mediaIntent(file,share);
            runOnUiThread(new Runnable(){public void run(){try{
                startActivity(Intent.createChooser(action,share?"Partager la vidéo":"Ouvrir la vidéo"));status.setText("Vidéo vérifiée.");
            }catch(ActivityNotFoundException e){status.setText("Aucune application compatible disponible.");}}});
        }});
    }
    private void confirmManagedMove(final org.json.JSONObject o){
        final boolean trash=o.has("pendingTrash")?o.optBoolean("pendingTrash"):!o.optBoolean("trashed");
        new AlertDialog.Builder(MainActivity.this).setTitle(trash?"Déplacer vers la corbeille ?":"Restaurer la vidéo ?").setMessage(o.optString("name")+" · "+o.optLong("size")+" octets. Aucun effacement définitif ni écrasement. Les sous-titres séparés restent en place.").setNegativeButton("Annuler",null).setPositiveButton(trash?"Déplacer":"Restaurer",new DialogInterface.OnClickListener(){public void onClick(DialogInterface dialog,int which){
            runJob("Contrôle de la vidéo…",new Job(){public void run()throws Exception{ManagedFiles.move(getContentResolver(),getPreferences(0),o.optString("id"),trash);final String msg=trash?"Vidéo en corbeille (restaurable).":"Vidéo restaurée.";runOnUiThread(new Runnable(){public void run(){status.setText(msg);record(msg);}});}});
        }}).show();
    }
    private void chooseRoot(){if(busy||exporting)return;Uri root=RootAccess.load(getContentResolver(),getPreferences(0));new AlertDialog.Builder(this).setTitle("Dossier de téléchargement").setMessage(root==null?"Choisissez un dossier indépendant. L’autorisation sera mémorisée si Android le permet.":"Un dossier indépendant est mémorisé. Vous pouvez en changer.").setNegativeButton("Annuler",null).setPositiveButton("Choisir",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){pickRoot(99);}}).show();}
    private void pickRoot(int request){exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(RootAccess.FLAGS|Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION),request);}catch(ActivityNotFoundException e){exporting=false;updateControls();status.setText("Sélecteur indisponible.");}}
    private void chooseFolder(){
        if(busy||exporting||selected.isEmpty())return;
        long total=0,max=0;int unknown=0;for(CatalogClient.Entry e:selected.values()){MediaPolicy.VideoFile f=MediaPolicy.pick(e.files,activeQuality(),subtitled.isChecked());if(f==null||f.size<=0){unknown++;continue;}total=total>Long.MAX_VALUE-f.size?Long.MAX_VALUE:total+f.size;max=Math.max(max,f.size);}long free=getCacheDir().getUsableSpace();String capacity=String.format(Locale.FRANCE,"%d vidéo(s) : %.1f Mio connus; %d taille(s) inconnue(s). Cache disponible : %.1f Mio.",selected.size(),total/1048576.0,unknown,free/1048576.0);if(max>free)capacity+="\nLe plus gros fichier dépasse le cache libre.";
        final Uri saved=RootAccess.load(getContentResolver(),getPreferences(0));
        AlertDialog.Builder prompt=new AlertDialog.Builder(this).setTitle("Confirmer le téléchargement").setMessage(capacity+"\nLes fichiers déjà conformes seront conservés. Choisissez un dossier indépendant, jamais JW Library.").setNegativeButton("Annuler",null).setPositiveButton("Choisir",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){pickRoot(92);}});
        if(saved!=null)prompt.setNeutralButton("Dossier mémorisé",new DialogInterface.OnClickListener(){public void onClick(DialogInterface d,int w){downloadBatch(saved);}});
        prompt.show();
    }
    private void downloadBatch(final Uri tree){
        final List<CatalogClient.Entry> list=new ArrayList<>(selected.values());final int quality=activeQuality();final boolean prefer=subtitled.isChecked();final long speed=activeRate();final int layout=organizeMode;final String template=organizeTemplate,chosenLang=lang;final boolean orig=originalNames,sidecars=autoSubtitles;cancel=false;transferring=true;
        runJob("Téléchargement de la sélection…",new Job(){public void run() throws Exception{
            int ok=0,failed=0,skipped=0,subtitlesSaved=0,subtitlesFailed=0;
            try{
                String id=DocumentsContract.getTreeDocumentId(tree);
                if(LibraryTools.protectedFolder(id)||LibraryTools.protectedFolder(tree.toString()))throw new IOException("Dossier JW Library refusé");
                Uri base=DocumentsContract.buildDocumentUriUsingTree(tree,id);
                Uri parent=DestinationStore.folder(getContentResolver(),base,"JW Video Downloader DEV");
                if(parent==null)throw new IOException("Impossible de créer un dossier DEV indépendant");
                Uri language=DestinationStore.folder(getContentResolver(),parent,MediaPolicy.safeName(chosenLang));
                for(final CatalogClient.Entry m:list){
                    if(cancel)break;MediaPolicy.VideoFile f=MediaPolicy.pick(m.files,quality,prefer);if(f==null){failed++;continue;}
                    File partial=new File(getCacheDir(),CatalogClient.partialName(f));Uri dest=null;
                    try{
                        Uri folder=language;for(String part:LibraryTools.organizedFolders(m,layout,template,chosenLang))folder=DestinationStore.folder(getContentResolver(),folder,part);
                        String filename=LibraryTools.organizedName(new LibraryTools.Match(m,f),orig);
                        if(DestinationStore.existingMatches(getContentResolver(),DestinationStore.find(getContentResolver(),folder,filename),f.md5,new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}})){skipped++;if(sidecars&&MediaPolicy.trusted(f.subtitle)){SubtitleStore.Result subResult=saveSidecar(folder,filename,f);subtitlesSaved+=subResult.saved;subtitlesFailed+=subResult.failed;}final String itemKey=key(m);runOnUiThread(new Runnable(){public void run(){selected.remove(itemKey);record(m.title+" : déjà conforme");render();updateControls();}});continue;}
                        CatalogClient.download(f,partial,new CatalogClient.Progress(){public void update(final long bytes){runOnUiThread(new Runnable(){public void run(){status.setText(m.title+" · "+bytes/1000000+" Mo");}});}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}},speed);
                        if(cancel)break;
                        dest=DocumentsContract.createDocument(getContentResolver(),folder,"video/mp4",filename);
                        if(dest==null)throw new IOException("Création du fichier refusée");
                        String sha=DestinationStore.copyFile(getContentResolver(),partial,dest,new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});
                        Uri verifiedDest=dest;dest=null;try{ManagedFiles.register(getContentResolver(),getPreferences(0),tree,folder,verifiedDest,filename,partial.length(),sha);}catch(Exception reg){final String detail=reg.getMessage();runOnUiThread(new Runnable(){public void run(){record("Fichier conservé; registre non écrit : "+detail);}});}
                        partial.delete();ok++;if(sidecars&&MediaPolicy.trusted(f.subtitle)){SubtitleStore.Result subResult=saveSidecar(folder,filename,f);subtitlesSaved+=subResult.saved;subtitlesFailed+=subResult.failed;}final String itemKey=key(m);
                        runOnUiThread(new Runnable(){public void run(){selected.remove(itemKey);record(m.title+" : enregistré");render();updateControls();}});
                    }catch(Exception e){if(dest!=null)try{DocumentsContract.deleteDocument(getContentResolver(),dest);}catch(Exception ignored){} if(cancel)break;failed++;final String error=e.getMessage();runOnUiThread(new Runnable(){public void run(){record(m.title+" : "+error);}});}
                }
                final String message=ok+" enregistré(s), "+failed+" échec(s), "+skipped+" déjà conforme(s), "+subtitlesSaved+" SRT, "+subtitlesFailed+" échec(s) SRT"+(cancel?" · interrompu":"");
                runOnUiThread(new Runnable(){public void run(){status.setText(message);}});
            }finally{runOnUiThread(new Runnable(){public void run(){transferring=false;updateControls();}});}
        }});
    }
    private SubtitleStore.Result saveSidecar(Uri folder,String filename,MediaPolicy.VideoFile f){try{return SubtitleStore.downloadInto(getContentResolver(),folder,Collections.singletonList(new SubtitleBatch.Item(SubtitleBatch.nameFor(filename),f.subtitle)),new SubtitleStore.Fetcher(){public byte[] fetch(String url)throws Exception{return CatalogClient.read(url,16*1024*1024);}},new CatalogClient.Cancel(){public boolean cancelled(){return cancel;}});}catch(Exception e){SubtitleStore.Result r=new SubtitleStore.Result();r.failed=1;return r;}}
    private void prepareSubtitle(final String title,final MediaPolicy.VideoFile f){
        runJob("Préparation des sous-titres…",new Job(){public void run() throws Exception{
            File file=File.createTempFile("jwvd-",".srt",getCacheDir());boolean ok=false;
            try{byte[] result=NativeCore.vttToSrt(CatalogClient.read(f.subtitle,16*1024*1024));try(OutputStream out=new FileOutputStream(file)){out.write(result);}ready(file,MediaPolicy.safeName(title)+".srt","application/x-subrip","Sous-titres convertis.");ok=true;}finally{if(!ok)file.delete();}
        }});
    }
    private void ready(final File file,final String name,final String mime,final String note){
        runOnUiThread(new Runnable(){public void run(){
            if(isDestroyed()){file.delete();return;}
            pending=file;exporting=true;updateControls();status.setText(note+" Choisissez où enregistrer le fichier.");
            Intent intent=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(mime).putExtra(Intent.EXTRA_TITLE,name);
            try{startActivityForResult(intent,91);}catch(ActivityNotFoundException e){file.delete();pending=null;exporting=false;status.setText("Aucun sélecteur de fichiers disponible.");updateControls();}
        }});
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);if(request==99){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null){try{RootAccess.remember(getContentResolver(),getPreferences(0),data.getData(),data.getFlags());status.setText("Dossier indépendant mémorisé.");}catch(Exception e){status.setText(e.getMessage());}}return;}if(request==98){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null)convertDocument(data.getData());return;}if(request==97){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null)downloadMissingSubtitles(data.getData());else subtitleQueue=Collections.emptyList();return;}if(request==95){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null){whisperModel=data.getData();exporting=true;updateControls();try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE),96);}catch(ActivityNotFoundException e){exporting=false;whisperModel=null;updateControls();}}return;}if(request==96){exporting=false;updateControls();Uri model=whisperModel;whisperModel=null;if(model!=null&&result==RESULT_OK&&data!=null&&data.getData()!=null)whisper(model,data.getData());return;}if(request==94){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null)organize(data.getData());return;}if(request==93){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null)scanFolder(data.getData());return;}if(request==92){exporting=false;updateControls();if(result==RESULT_OK&&data!=null&&data.getData()!=null){try{RootAccess.remember(getContentResolver(),getPreferences(0),data.getData(),data.getFlags());}catch(Exception ignored){}downloadBatch(data.getData());}return;}if(request!=91||pending==null)return;
        final File file=pending;pending=null;exporting=false;
        if(result!=RESULT_OK||data==null||data.getData()==null){file.delete();status.setText("Enregistrement annulé.");updateControls();return;}
        final Uri uri=data.getData();
        if(LibraryTools.protectedFolder(uri.toString())){file.delete();status.setText("Dossier JW Library refusé.");updateControls();return;}
        // Queue export after the preceding preparation job, even if its final UI callback is pending.
        busy=true;updateControls();status.setText("Enregistrement…");
        worker.submit(new Runnable(){public void run(){String msg;
            try{DestinationStore.copyFile(getContentResolver(),file,uri,new CatalogClient.Cancel(){public boolean cancelled(){return false;}});msg="Enregistrement terminé et relu.";
            }catch(Exception e){msg="Échec de l'enregistrement : "+e.getMessage();}finally{file.delete();}
            final String resultText=msg;runOnUiThread(new Runnable(){public void run(){busy=false;status.setText(resultText);record(resultText);updateControls();}});
        }});
    }
    @Override protected void onPause(){super.onPause();if(rate!=null)saveSettings();}
    @Override protected void onDestroy(){super.onDestroy();cancel=true;if(whisperRunning&&WhisperNative.available)WhisperNative.stop();worker.shutdownNow();if(pending!=null)pending.delete();}
}

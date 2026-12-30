package org.jwvd.portability.qa;
import org.json.*;
import java.net.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
final class CatalogClient {
    static final String API="https://b.jw-cdn.org/apis/mediator/v1";
    static class Entry {
        final String key,title,natural,published,updated,category; final List<String> categoryPath; final List<MediaPolicy.VideoFile> files;
        Entry(String k,String t,List<MediaPolicy.VideoFile> f){this(k,t,f,k,"","");}
        Entry(String k,String t,List<MediaPolicy.VideoFile> f,String n,String p,String u){this(k,t,f,n,p,u,"");}
        Entry(String k,String t,List<MediaPolicy.VideoFile> f,String n,String p,String u,String c){key=k;title=t;files=f;natural=n;published=p;updated=u;category=c;categoryPath=c.isEmpty()?Collections.<String>emptyList():Collections.singletonList(c);}
        Entry(Entry e,List<String> path){key=e.key;title=e.title;files=e.files;natural=e.natural;published=e.published;updated=e.updated;categoryPath=Collections.unmodifiableList(new ArrayList<>(path));category=path.isEmpty()?"":path.get(path.size()-1);}
    }
    static class Category {
        final String name; final List<Entry> children, media;
        Category(String n,List<Entry> c,List<Entry> m){name=n;children=c;media=m;}
    }
    static String token(String s) throws IOException {
        if(!s.matches("[A-Za-z0-9_-]{1,160}"))throw new IOException("Identifiant invalide");
        return s;
    }
    static HttpURLConnection connect(String url) throws IOException { return connect(url,0); }
    static HttpURLConnection connect(String url,long offset) throws IOException {
        for(int i=0;i<5;i++){
            if(!MediaPolicy.trusted(url))throw new IOException("Adresse hors domaine JW autorisé");
            HttpURLConnection c=(HttpURLConnection)new URL(url).openConnection();
            c.setInstanceFollowRedirects(false);c.setConnectTimeout(15000);c.setReadTimeout(30000);
            c.setRequestProperty("User-Agent","JW-Video-Downloader/4.20.0-DEV");
            if(offset>0)c.setRequestProperty("Range","bytes="+offset+"-");
            c.setRequestProperty("Accept-Encoding","identity");
            int status=c.getResponseCode();
            if(status>=300&&status<400){String next=c.getHeaderField("Location");c.disconnect();if(next==null)throw new IOException("Redirection invalide");url=new URL(new URL(url),next).toString();continue;}
            if(status!=200 && !(offset>0 && status==206)){c.disconnect();throw new IOException("HTTP "+status);}
            return c;
        }
        throw new IOException("Trop de redirections");
    }
    static byte[] read(String url,int max) throws IOException {
        HttpURLConnection c=connect(url);
        try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
            byte[] buf=new byte[32768];int n;while((n=in.read(buf))!=-1){if(out.size()+n>max)throw new IOException("Réponse trop volumineuse");out.write(buf,0,n);}return out.toByteArray();
        }finally{c.disconnect();}
    }
    static JSONObject json(String path) throws Exception {return new JSONObject(new String(read(API+path,24*1024*1024),StandardCharsets.UTF_8));}
    static JSONArray array(JSONObject o,String k){JSONArray a=o.optJSONArray(k);return a==null?new JSONArray():a;}
    static List<Entry> languages() throws Exception {
        JSONArray a=array(json("/languages/F/web?clientType=www"),"languages");List<Entry> result=new ArrayList<>();
        for(int i=0;i<a.length();i++){JSONObject j=a.getJSONObject(i);result.add(new Entry(j.getString("code"),j.getString("name"),null));}
        Collections.sort(result,new Comparator<Entry>(){public int compare(Entry a,Entry b){return a.title.compareToIgnoreCase(b.title);}});return result;
    }
    static Category category(String lang,String key) throws Exception {return category(lang,key,true);}
    static boolean includeCategory(String key,boolean audio){return audio||!"VODAudioDescriptions".equals(key);}
    static Category category(String lang,String key,boolean audio) throws Exception {
        String path="/categories/"+token(lang)+"/"+token(key);List<Entry> children=new ArrayList<>(),media=new ArrayList<>();
        JSONObject basic=json(path+"?detailed=0&clientType=www&mediaLimit=0").getJSONObject("category");
        JSONArray subs=array(basic,"subcategories");
        for(int i=0;i<subs.length();i++){JSONObject o=subs.getJSONObject(i);if(array(o,"tags").toString().contains("\"WebFeatured\"")||!includeCategory(o.getString("key"),audio))continue;children.add(new Entry(o.getString("key"),o.optString("name"),null));}
        Set<String> seen=new HashSet<>();
        for(int offset=0;offset<10000;offset+=100){
            JSONObject response=json(path+"?detailed=1&clientType=www&limit=100&offset="+offset);
            JSONArray a=array(response.getJSONObject("category"),"media");
            for(int i=0;i<a.length();i++){
                Entry e=mediaEntry(a.getJSONObject(i));if(e!=null && seen.add(e.key))media.add(e);
            }
            JSONObject p=response.optJSONObject("pagination");if(p==null||offset+100>=p.optInt("totalCount")||a.length()==0)break;
            if(offset==9900)throw new IOException("Pagination excessive");
        }
        return new Category(basic.optString("name",key),children,media);
    }
    static Entry mediaEntry(JSONObject m) throws Exception {
        String natural=m.optString("languageAgnosticNaturalKey");String id=natural.isEmpty()?m.optString("guid"):natural;
        if(id.isEmpty())return null;
        JSONArray fs=array(m,"files");List<MediaPolicy.VideoFile> files=new ArrayList<>();String published=m.optString("firstPublished"),updated="";
        for(int f=0;f<fs.length();f++){
            JSONObject v=fs.getJSONObject(f);String mod=v.optString("modifiedDatetime");
            if(mod.length()>=10 && published.length()>=10 && mod.substring(0,10).compareTo(published.substring(0,10))>0 && mod.compareTo(updated)>0)updated=mod;
            if(!"video/mp4".equals(v.optString("mimetype")))continue;JSONObject sub=v.optJSONObject("subtitles");
            files.add(new MediaPolicy.VideoFile(v.optString("label"),v.optString("progressiveDownloadURL"),v.optString("checksum"),sub==null?"":sub.optString("url"),v.optLong("filesize"),v.optBoolean("subtitled")));
        }
        return files.isEmpty()?null:new Entry(id,m.optString("title"),files,natural,published,updated,m.optString("primaryCategory"));
    }
    static List<Entry> mediaItem(String lang,String natural) throws Exception {
        JSONArray a=array(json("/media-items/"+token(lang)+"/"+token(natural)+"?clientType=www"),"media");
        List<Entry> result=new ArrayList<>();for(int i=0;i<a.length();i++){Entry e=mediaEntry(a.getJSONObject(i));if(e!=null)result.add(e);}return result;
    }
    static List<Entry> index(String lang,String root,Progress progress,Cancel cancel) throws Exception {return index(lang,root,progress,cancel,true);}
    static List<Entry> index(String lang,String root,Progress progress,Cancel cancel,boolean audio) throws Exception {
        LinkedHashMap<String,Entry> all=new LinkedHashMap<>();Set<String> seen=new HashSet<>();ArrayDeque<String> queue=new ArrayDeque<>();queue.add(root);Map<String,List<String>> paths=new HashMap<>();paths.put(root,Collections.<String>emptyList());
        while(!queue.isEmpty()){
            if(cancel.cancelled()||Thread.currentThread().isInterrupted())throw new InterruptedIOException("Catalogue interrompu");
            String key=queue.removeFirst();if(!seen.add(key))continue;
            if(seen.size()>1000||all.size()>100000)throw new IOException("Catalogue trop volumineux; aucune liste partielle publiée");
            Category c=category(lang,key,audio);List<String> path=paths.get(key);if(path==null)path=Collections.emptyList();for(Entry e:c.children)if(!seen.contains(e.key)&&!paths.containsKey(e.key)){List<String> child=new ArrayList<>(path);child.add(e.title);paths.put(e.key,child);queue.add(e.key);}
            List<String> actual=path.isEmpty()?Collections.singletonList(c.name):path;for(Entry m:c.media)if(!all.containsKey(m.key))all.put(m.key,new Entry(m,actual));progress.update(seen.size());
        }
        return new ArrayList<>(all.values());
    }
    interface Progress {void update(long bytes);}
    interface Cancel {boolean cancelled();}
    static String hex(byte[] bytes) {
        StringBuilder hash=new StringBuilder();for(byte b:bytes)hash.append(String.format(Locale.ROOT,"%02x",b&255));return hash.toString();
    }
    static String partialName(MediaPolicy.VideoFile file) throws Exception {
        return "jwvd-"+hex(MessageDigest.getInstance("SHA-256").digest((file.url+"|"+file.md5).getBytes(StandardCharsets.UTF_8)))+".part";
    }
    static void download(MediaPolicy.VideoFile file,File temp,Progress progress) throws Exception {
        download(file,temp,progress,new Cancel(){public boolean cancelled(){return false;}},0);
    }
    static void download(MediaPolicy.VideoFile file,File temp,Progress progress,Cancel cancel,long rate) throws Exception {
        long have=temp.length();
        if(file.size>0 && have>file.size){if(!temp.delete())throw new IOException("Fichier partiel inaccessible");have=0;}
        if(file.size>0 && file.size-have>temp.getParentFile().getUsableSpace())throw new IOException("Espace disque insuffisant");
        if(have>0 && file.md5.isEmpty()){if(!temp.delete())throw new IOException("Fichier partiel inaccessible");have=0;}
        // A complete cached file can be reused only after size and MD5 verification.
        if(file.size<=0 || have!=file.size || file.md5.isEmpty()){
            HttpURLConnection c=connect(file.url,have);
            boolean resumed=have>0&&c.getResponseCode()==206;
            if(resumed){
                String range=c.getHeaderField("Content-Range");
                if(range==null||!range.startsWith("bytes "+have+"-")){c.disconnect();throw new IOException("Réponse de reprise incorrecte");}
            }else have=0;
            long total=have,next=have,got=0,start=System.nanoTime();
            try(InputStream in=c.getInputStream();OutputStream out=new FileOutputStream(temp,resumed)){
                byte[] buf=new byte[65536];int n;
                while((n=in.read(buf))!=-1){
                    if(cancel.cancelled()||Thread.currentThread().isInterrupted())throw new InterruptedIOException("Téléchargement interrompu — reprise possible");
                    total+=n;got+=n;
                    long max=file.size>0?file.size:4L*1024*1024*1024;
                    if(total>max)throw new IOException("Taille supérieure à la limite");
                    out.write(buf,0,n);
                    if(total>=next){progress.update(total);next=total+1024*1024;}
                    if(rate>0){
                        long wait=(long)(got*1000.0/rate)-(System.nanoTime()-start)/1000000;
                        while(wait>0){if(cancel.cancelled())throw new InterruptedIOException("Téléchargement interrompu");long step=Math.min(wait,200);Thread.sleep(step);wait-=step;}
                    }
                }
            }finally{c.disconnect();}
        }
        if(file.size>0&&temp.length()!=file.size)throw new IOException("Taille incorrecte — reprise possible");
        MessageDigest md=MessageDigest.getInstance("MD5");
        try(InputStream in=new FileInputStream(temp)){
            byte[] buf=new byte[65536];int n;while((n=in.read(buf))!=-1){if(cancel.cancelled()||Thread.currentThread().isInterrupted())throw new InterruptedIOException("Vérification interrompue");md.update(buf,0,n);}
        }
        if(!file.md5.isEmpty()&&!hex(md.digest()).equalsIgnoreCase(file.md5)){
            if(!temp.delete())throw new IOException("MD5 incorrect; impossible de supprimer le fichier partiel");
            throw new IOException("Vérification MD5 échouée — relancez le téléchargement");
        }
        progress.update(temp.length());
    }
}

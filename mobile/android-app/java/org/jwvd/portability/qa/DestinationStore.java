package org.jwvd.portability.qa;
import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import java.io.*;
import java.util.*;
import java.security.MessageDigest;
final class DestinationStore {
 static final String DIR=DocumentsContract.Document.MIME_TYPE_DIR;
 static final class Child {final Uri uri; final String mime; Child(Uri u,String m){uri=u;mime=m;}}
 static Child find(ContentResolver r,Uri folder,String name)throws IOException{
  String id=DocumentsContract.getDocumentId(folder);Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(folder,id);
  Child found=null;int n=0;
  try(Cursor c=r.query(children,new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID,DocumentsContract.Document.COLUMN_DISPLAY_NAME,DocumentsContract.Document.COLUMN_MIME_TYPE},null,null,null)){
   if(c==null)throw new IOException("Dossier inaccessible");
   while(c.moveToNext()){if(++n>50000)throw new IOException("Dossier trop volumineux");
    if(name.equalsIgnoreCase(c.getString(1))){if(found!=null)throw new IOException("Nom ambigu");found=new Child(DocumentsContract.buildDocumentUriUsingTree(folder,c.getString(0)),c.getString(2));}}
  }
  return found;
 }
 static Uri folder(ContentResolver r,Uri parent,String name)throws IOException{
  Child old=find(r,parent,name);if(old!=null){if(!DIR.equals(old.mime))throw new IOException("Un fichier porte le nom du dossier");return old.uri;}
  Uri created=DocumentsContract.createDocument(r,parent,DIR,name);if(created==null)throw new IOException("Création du dossier refusée");return created;
 }
 static String digest(InputStream in,String algorithm,CatalogClient.Cancel cancel)throws Exception{
  if(in==null)throw new IOException("Lecture impossible");MessageDigest md=MessageDigest.getInstance(algorithm);
  try(InputStream owned=in){byte[] b=new byte[65536];int n;while((n=owned.read(b))!=-1){if(cancel.cancelled())throw new InterruptedIOException("Arrêt");md.update(b,0,n);}}
  return CatalogClient.hex(md.digest());
 }
 static boolean existingMatches(ContentResolver r,Child child,String md5,CatalogClient.Cancel cancel)throws Exception{
  if(child==null)return false;if(DIR.equals(child.mime)||!md5.matches("[a-fA-F0-9]{32}")||!digest(r.openInputStream(child.uri),"MD5",cancel).equalsIgnoreCase(md5))throw new IOException("Fichier existant différent ou non vérifiable; conservé");
  return true;
 }
 static String copyFile(ContentResolver r,File source,Uri dest,CatalogClient.Cancel cancel)throws Exception{
  String hash=digest(new FileInputStream(source),"SHA-256",cancel);long total=0;
  try(InputStream in=new FileInputStream(source);OutputStream out=r.openOutputStream(dest,"w")){
   if(out==null)throw new IOException("Destination inaccessible");byte[] b=new byte[65536];int n;while((n=in.read(b))!=-1){if(cancel.cancelled())throw new InterruptedIOException("Arrêt");out.write(b,0,n);total+=n;}
  }
  if(total!=source.length()||!hash.equals(digest(r.openInputStream(dest),"SHA-256",cancel)))throw new IOException("Relecture SHA-256 non conforme");
  return hash;
 }
}
